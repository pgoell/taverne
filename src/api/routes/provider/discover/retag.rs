use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures_util::StreamExt;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::jobs::{JobKind, JobStatus};
use super::taxonomy::{
    DEFAULT_MAX_CARD_CHARS, DEFAULT_RETAG_MODEL, ParsedTagging, build_retag_messages,
    parse_retag_response,
};
use crate::api::error::Error;
use crate::api::state::Shared;
use crate::provider::backend::{Backend, Caching, Effort, Event, Reasoning, Request, Sampling};
use crate::provider::chat::connect::{Api, Client};
use crate::provider::error::ProviderError;
use crate::store::characters::Characters;
use crate::store::index::CardProfile;
use crate::store::index::discover::{AiTagRecord, DiscoverStore};
use crate::store::settings::secrets::Service;

const RETAG_BATCH: usize = 5;
const RETAG_ATTEMPTS: usize = 2;

/// How AI-generated tags are written after GLM-5.2 produces them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = discover::ApplyMode)]
pub enum ApplyMode {
    /// Store only in `_taverne/discover.sqlite` for the recommender; leave card PNGs untouched.
    #[default]
    RecommenderOnly,
    /// Store in Discover and merge canonical tags into each character card PNG.
    MergeCardTags,
    /// Store in Discover and replace each character card PNG's tags with the canonical tags.
    ReplaceCardTags,
}

/// Options for starting a full or incremental GLM-5.2 retagging job.
#[derive(Clone, Debug)]
pub struct RetagOptions {
    pub model: String,
    pub apply_mode: ApplyMode,
    pub only_missing: bool,
    pub max_card_chars: usize,
}

/// Starts a background job that retags cards using GLM-5.2 (or the chosen
/// model) with reasoning disabled and system-prompt caching enabled.
pub fn start_retag_job(shared: Shared, mut options: RetagOptions) -> Result<JobStatus, Error> {
    if options.model.trim().is_empty() {
        options.model = DEFAULT_RETAG_MODEL.to_owned();
    }
    if options.max_card_chars == 0 {
        options.max_card_chars = DEFAULT_MAX_CARD_CHARS;
    }
    let client = retag_client(&shared)?;
    let cards = shared.index()?.card_profiles()?;
    let store = shared.discover_store();
    let existing = store.all_ai_tags()?;
    let pending: Vec<CardProfile> = cards
        .into_iter()
        .filter(|card| {
            !options.only_missing
                || !existing
                    .get(&card.stem)
                    .is_some_and(|rec| rec.profile_hash == card.profile_hash)
        })
        .collect();
    let jobs = shared.discover_jobs();
    let cancel = jobs.begin(JobKind::Retag, options.model.clone(), pending.len())?;
    let snapshot = jobs.snapshot();

    tokio::spawn(async move {
        run_retag_job(shared, client, options, pending, cancel).await;
    });
    Ok(snapshot)
}

fn retag_client(shared: &Shared) -> Result<Client, Error> {
    if let Some((key, _)) = shared.key(Service::OpenRouter)? {
        return Ok(
            Client::new(Api::OpenRouter, key, shared.models().to_owned())
                .with_policy(shared.outbound_policy()),
        );
    }
    Ok(shared.connect(&shared.settings()?)?.client)
}

#[derive(Debug)]
struct BatchError {
    message: String,
    retryable: bool,
    fallback_single: bool,
}

impl BatchError {
    fn from_provider(err: ProviderError) -> Self {
        let (retryable, fallback_single) = match &err {
            ProviderError::RateLimit
            | ProviderError::Upstream { .. }
            | ProviderError::Transport(_)
            | ProviderError::Protocol { .. } => (true, true),
            ProviderError::Refused { .. } | ProviderError::BadRequest { .. } => (false, true),
            ProviderError::NoKey { .. }
            | ProviderError::NoProviderKey { .. }
            | ProviderError::NoModel
            | ProviderError::BadKey
            | ProviderError::NoCredit
            | ProviderError::ModelGone { .. }
            | ProviderError::Blocked(_) => (false, false),
        };
        Self {
            message: err.to_string(),
            retryable,
            fallback_single,
        }
    }

    fn transient(message: String) -> Self {
        Self {
            message,
            retryable: true,
            fallback_single: true,
        }
    }

    fn cancelled() -> Self {
        Self {
            message: "cancelled".to_owned(),
            retryable: false,
            fallback_single: false,
        }
    }
}

async fn run_retag_job(
    shared: Shared,
    client: Client,
    options: RetagOptions,
    pending: Vec<CardProfile>,
    cancel: Arc<AtomicBool>,
) {
    let jobs = shared.discover_jobs();
    let store = shared.discover_store();
    let mut cancelled = false;
    let mut edited = Vec::new();
    for batch in pending.chunks(RETAG_BATCH) {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let refs: Vec<&CardProfile> = batch.iter().collect();
        let (saved_stems, last_err, fallback_single) =
            match tag_batch_with_retry(&client, &options, &refs, &cancel).await {
                Ok(parsed) => {
                    let (saved, err) =
                        persist_batch(&shared, store, batch, parsed, &options, &mut edited);
                    (saved, err, true)
                }
                Err(err) => (HashSet::new(), Some(err.message), err.fallback_single),
            };
        if !saved_stems.is_empty() {
            jobs.advance(saved_stems.len(), 0, None);
        }
        let missing: Vec<&CardProfile> = batch
            .iter()
            .filter(|card| !saved_stems.contains(&card.stem))
            .collect();
        if missing.is_empty() {
            continue;
        }
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        if batch.len() == 1 || !fallback_single {
            jobs.advance(0, missing.len(), last_err);
            continue;
        }
        if retry_missing_cards(
            &shared,
            &client,
            &options,
            &missing,
            last_err,
            &cancel,
            &mut edited,
        )
        .await
        {
            cancelled = true;
            break;
        }
    }
    jobs.finish(cancelled, rehash(&shared, store, edited).err());
}

fn rehash(
    shared: &Shared,
    store: &DiscoverStore,
    mut edited: Vec<AiTagRecord>,
) -> Result<(), String> {
    if edited.is_empty() {
        return Ok(());
    }
    let fresh_cards = shared
        .index()
        .and_then(|index| Ok(index.card_profiles()?))
        .map_err(|err| err.to_string())?;
    let hashes: HashMap<String, i64> = fresh_cards
        .into_iter()
        .map(|card| (card.stem, card.profile_hash))
        .collect();
    for record in &mut edited {
        if let Some(&hash) = hashes.get(&record.stem) {
            record.profile_hash = hash;
        }
    }
    store.upsert_ai_tags(&edited).map_err(|err| err.to_string())
}

async fn retry_missing_cards(
    shared: &Shared,
    client: &Client,
    options: &RetagOptions,
    missing: &[&CardProfile],
    mut fallback_err: Option<String>,
    cancel: &AtomicBool,
    edited: &mut Vec<AiTagRecord>,
) -> bool {
    let jobs = shared.discover_jobs();
    let store = shared.discover_store();
    for &card in missing {
        if cancel.load(Ordering::Relaxed) {
            return true;
        }
        let single = [card.clone()];
        let single_ref = [card];
        match tag_batch_with_retry(client, options, &single_ref, cancel).await {
            Ok(parsed) => {
                let (one_saved, one_err) =
                    persist_batch(shared, store, &single, parsed, options, edited);
                if one_saved.is_empty() {
                    jobs.advance(0, 1, one_err.or_else(|| fallback_err.take()));
                } else {
                    jobs.advance(1, 0, None);
                }
            }
            Err(err) => {
                if cancel.load(Ordering::Relaxed) {
                    return true;
                }
                jobs.advance(0, 1, Some(err.message));
            }
        }
    }
    false
}

async fn tag_batch_with_retry(
    client: &Client,
    options: &RetagOptions,
    batch: &[&CardProfile],
    cancel: &AtomicBool,
) -> Result<Vec<ParsedTagging>, BatchError> {
    let mut last_err = BatchError::cancelled();
    for attempt in 0..RETAG_ATTEMPTS {
        if cancel.load(Ordering::Relaxed) {
            return Err(BatchError::cancelled());
        }
        match tag_batch(client, options, batch).await {
            Ok(parsed) => return Ok(parsed),
            Err(err) => {
                let retryable = err.retryable;
                last_err = err;
                if !retryable {
                    return Err(last_err);
                }
                if attempt + 1 < RETAG_ATTEMPTS {
                    tokio::time::sleep(Duration::from_millis(600 * (attempt as u64 + 1))).await;
                }
            }
        }
    }
    Err(last_err)
}

async fn tag_batch(
    client: &Client,
    options: &RetagOptions,
    batch: &[&CardProfile],
) -> Result<Vec<ParsedTagging>, BatchError> {
    let mut request = Request::new(
        &options.model,
        build_retag_messages(batch, options.max_card_chars),
    );
    request.sampling = Sampling {
        temperature: Some(0.1),
        max_tokens: Some(2_000),
        ..Sampling::default()
    };
    request.reasoning = Some(Reasoning {
        include: false,
        effort: Some(Effort::None),
    });
    request.caching = Caching {
        system_prompt: true,
        ..Caching::default()
    };
    let mut events = client
        .reply(&request)
        .await
        .map_err(BatchError::from_provider)?;
    let mut text = String::new();
    while let Some(event) = events.next().await {
        if let Event::Text(piece) = event.map_err(BatchError::from_provider)? {
            text.push_str(&piece);
        }
    }
    let stems: Vec<&str> = batch.iter().map(|card| card.stem.as_str()).collect();
    parse_retag_response(&text, &stems).map_err(BatchError::transient)
}

fn persist_batch(
    shared: &Shared,
    store: &DiscoverStore,
    batch: &[CardProfile],
    parsed: Vec<ParsedTagging>,
    options: &RetagOptions,
    edited: &mut Vec<AiTagRecord>,
) -> (HashSet<String>, Option<String>) {
    let now_ms = Timestamp::now().as_millisecond();
    let by_stem: HashMap<&str, &CardProfile> = batch
        .iter()
        .map(|card| (card.stem.as_str(), card))
        .collect();
    let mut records = Vec::new();
    let mut last_error = None;

    for item in parsed {
        let Some(&card) = by_stem.get(item.stem.as_str()) else {
            continue;
        };
        if item.tags.is_empty() {
            last_error = Some(format!("model returned no usable tags for {}", card.stem));
            continue;
        }
        if options.apply_mode != ApplyMode::RecommenderOnly
            && let Err(err) = apply_tags_to_card(shared, &card.stem, &item.tags, options.apply_mode)
        {
            last_error = Some(err.to_string());
            continue;
        }
        records.push(AiTagRecord {
            stem: card.stem.clone(),
            profile_hash: card.profile_hash,
            model: options.model.clone(),
            tags: item.tags,
            summary: item.summary,
            updated_at_ms: now_ms,
        });
    }

    if let Err(err) = store.upsert_ai_tags(&records) {
        return (HashSet::new(), Some(err.to_string()));
    }
    let saved: HashSet<String> = records.iter().map(|rec| rec.stem.clone()).collect();
    if options.apply_mode != ApplyMode::RecommenderOnly {
        edited.extend(records);
    }
    (saved, last_error)
}

fn apply_tags_to_card(
    shared: &Shared,
    stem: &str,
    new_tags: &[String],
    mode: ApplyMode,
) -> Result<(), Error> {
    if new_tags.is_empty() {
        return Ok(());
    }
    let characters = Characters::new(shared.data().clone());
    let mut found = characters.read(stem)?;
    found.card.tags = match mode {
        ApplyMode::RecommenderOnly => found.card.tags,
        ApplyMode::ReplaceCardTags => new_tags.to_vec(),
        ApplyMode::MergeCardTags => merge_tag_lists(&found.card.tags, new_tags),
    };
    characters.edit(stem, &found.card)?;
    Ok(())
}

fn merge_tag_lists(existing: &[String], added: &[String]) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for tag in existing.iter().chain(added.iter()) {
        let key = tag.trim().to_lowercase();
        if !key.is_empty() && seen.insert(key) {
            out.push(tag.trim().to_owned());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use axum::Router;
    use axum::http::{StatusCode, header};
    use axum::routing::post;
    use serde_json::{Value, json};
    use tokio::net::TcpListener;

    use super::{ApplyMode, BatchError, RetagOptions, tag_batch_with_retry};
    use crate::provider::chat::connect::{Api, Client};
    use crate::provider::error::ProviderError;
    use crate::provider::http::Policy;
    use crate::provider::key::Key;
    use crate::store::index::CardProfile;

    fn card(stem: &str) -> CardProfile {
        CardProfile {
            stem: stem.to_owned(),
            name: stem.to_owned(),
            tags: Vec::new(),
            fav: false,
            creator: String::new(),
            profile: format!("Name: {stem}"),
            profile_hash: 1,
            has_lorebook: false,
            alt_greetings: 0,
            modified: jiff::Timestamp::UNIX_EPOCH,
        }
    }

    fn options() -> RetagOptions {
        RetagOptions {
            model: "z-ai/glm-5.2".to_owned(),
            apply_mode: ApplyMode::RecommenderOnly,
            only_missing: true,
            max_card_chars: 1_000,
        }
    }

    #[test]
    fn classifies_provider_errors_for_retry_and_fallback() {
        let auth = BatchError::from_provider(ProviderError::BadKey);
        assert!(!auth.retryable && !auth.fallback_single);
        let credit = BatchError::from_provider(ProviderError::NoCredit);
        assert!(!credit.retryable && !credit.fallback_single);
        let refused = BatchError::from_provider(ProviderError::Refused {
            reasons: vec!["safety".to_owned()],
        });
        assert!(!refused.retryable && refused.fallback_single);
        let rate = BatchError::from_provider(ProviderError::RateLimit);
        assert!(rate.retryable && rate.fallback_single);
    }

    #[tokio::test]
    async fn retries_transient_failure_and_skips_retry_on_unauthorized() {
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&calls);
        let mock = Router::new().route(
            "/chat/completions",
            post(move |axum::Json(_body): axum::Json<Value>| {
                let seen = Arc::clone(&seen);
                async move {
                    if seen.fetch_add(1, Ordering::SeqCst) == 0 {
                        let chunk = json!({"choices": [{"delta": {"content": "not json"}, "finish_reason": "stop"}]});
                        return (
                            StatusCode::OK,
                            [(header::CONTENT_TYPE, "text/event-stream")],
                            format!("data: {chunk}\n\ndata: [DONE]\n\n"),
                        );
                    }
                    let content = json!({"cards": [{"id": 1, "tags": ["fantasy"], "summary": "Ok."}]}).to_string();
                    let chunk = json!({"choices": [{"delta": {"content": content}, "finish_reason": "stop"}]});
                    (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "text/event-stream")],
                        format!("data: {chunk}\n\ndata: [DONE]\n\n"),
                    )
                }
            }),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, mock).await.unwrap();
        });

        let client = Client::new(
            Api::OpenRouter,
            Key::new("sk-test"),
            format!("http://{addr}"),
        )
        .with_policy(Policy::AllowPrivate);
        let alpha = card("Alpha");
        let parsed = tag_batch_with_retry(&client, &options(), &[&alpha], &AtomicBool::new(false))
            .await
            .expect("second attempt succeeds");
        assert_eq!(parsed.len(), 1);
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        let auth_calls = Arc::new(AtomicUsize::new(0));
        let auth_seen = Arc::clone(&auth_calls);
        let auth_mock = Router::new().route(
            "/chat/completions",
            post(move || {
                let auth_seen = Arc::clone(&auth_seen);
                async move {
                    auth_seen.fetch_add(1, Ordering::SeqCst);
                    (
                        StatusCode::UNAUTHORIZED,
                        axum::Json(json!({"error": {"code": 401, "message": "bad key"}})),
                    )
                }
            }),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, auth_mock).await.unwrap();
        });

        let auth_client = Client::new(
            Api::OpenRouter,
            Key::new("sk-bad"),
            format!("http://{addr}"),
        )
        .with_policy(Policy::AllowPrivate);
        let err =
            tag_batch_with_retry(&auth_client, &options(), &[&alpha], &AtomicBool::new(false))
                .await
                .expect_err("401 should fail");
        assert!(!err.fallback_single);
        assert_eq!(auth_calls.load(Ordering::SeqCst), 1);
    }
}
