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
    let store = DiscoverStore::new(shared.data());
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

async fn run_retag_job(
    shared: Shared,
    client: Client,
    options: RetagOptions,
    pending: Vec<CardProfile>,
    cancel: Arc<AtomicBool>,
) {
    let jobs = shared.discover_jobs();
    let store = DiscoverStore::new(shared.data());
    let mut cancelled = false;
    for batch in pending.chunks(RETAG_BATCH) {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let refs: Vec<&CardProfile> = batch.iter().collect();
        let (saved_stems, last_err) =
            match tag_batch_with_retry(&client, &options, &refs, &cancel).await {
                Ok(parsed) => persist_batch(&shared, &store, batch, parsed, &options),
                Err(err) => (HashSet::new(), Some(err)),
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
        if batch.len() == 1 {
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            jobs.advance(0, 1, last_err);
            continue;
        }
        if retry_missing_cards(
            &shared, &store, &client, &options, &missing, last_err, &cancel,
        )
        .await
        {
            cancelled = true;
            break;
        }
    }
    jobs.finish(cancelled, None);
}

async fn retry_missing_cards(
    shared: &Shared,
    store: &DiscoverStore,
    client: &Client,
    options: &RetagOptions,
    missing: &[&CardProfile],
    mut fallback_err: Option<String>,
    cancel: &AtomicBool,
) -> bool {
    let jobs = shared.discover_jobs();
    for &card in missing {
        if cancel.load(Ordering::Relaxed) {
            return true;
        }
        let single = [card.clone()];
        let single_ref = [card];
        match tag_batch_with_retry(client, options, &single_ref, cancel).await {
            Ok(parsed) => {
                let (one_saved, one_err) = persist_batch(shared, store, &single, parsed, options);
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
                jobs.advance(0, 1, Some(err));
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
) -> Result<Vec<ParsedTagging>, String> {
    let mut last_err = String::new();
    for attempt in 0..RETAG_ATTEMPTS {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".to_owned());
        }
        match tag_batch(client, options, batch).await {
            Ok(parsed) => return Ok(parsed),
            Err(err) => {
                last_err = err;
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
) -> Result<Vec<ParsedTagging>, String> {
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
        .map_err(|err| err.to_string())?;
    let mut text = String::new();
    while let Some(event) = events.next().await {
        if let Event::Text(piece) = event.map_err(|err| err.to_string())? {
            text.push_str(&piece);
        }
    }
    let stems: Vec<&str> = batch.iter().map(|card| card.stem.as_str()).collect();
    parse_retag_response(&text, &stems)
}

fn persist_batch(
    shared: &Shared,
    store: &DiscoverStore,
    batch: &[CardProfile],
    parsed: Vec<ParsedTagging>,
    options: &RetagOptions,
) -> (HashSet<String>, Option<String>) {
    let now_ms = Timestamp::now().as_millisecond();
    let by_stem: HashMap<&str, &CardProfile> = batch
        .iter()
        .map(|card| (card.stem.as_str(), card))
        .collect();
    let mut records = Vec::new();
    let mut edited_any = false;
    let mut last_error = None;

    for item in parsed {
        let Some(&card) = by_stem.get(item.stem.as_str()) else {
            continue;
        };
        if item.tags.is_empty() {
            last_error = Some(format!("model returned no usable tags for {}", card.stem));
            continue;
        }
        if options.apply_mode != ApplyMode::RecommenderOnly {
            match apply_tags_to_card(shared, &card.stem, &item.tags, options.apply_mode) {
                Ok(()) => edited_any = true,
                Err(err) => {
                    last_error = Some(err.to_string());
                    continue;
                }
            }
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

    if edited_any && let Ok(fresh_cards) = shared.index().and_then(|idx| Ok(idx.card_profiles()?)) {
        let hashes: HashMap<String, i64> = fresh_cards
            .into_iter()
            .map(|c| (c.stem, c.profile_hash))
            .collect();
        for rec in &mut records {
            if let Some(&hash) = hashes.get(&rec.stem) {
                rec.profile_hash = hash;
            }
        }
    }

    if let Err(err) = store.upsert_ai_tags(&records) {
        return (HashSet::new(), Some(err.to_string()));
    }
    let saved: HashSet<String> = records.into_iter().map(|rec| rec.stem).collect();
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
