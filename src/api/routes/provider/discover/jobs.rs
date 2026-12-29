use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use futures_util::StreamExt;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::taxonomy::{
    DEFAULT_EMBED_MODEL, DEFAULT_MAX_CARD_CHARS, DEFAULT_RETAG_MODEL, DISCOVER_COLLECTION,
    ParsedTagging, build_retag_messages, parse_retag_response,
};
use crate::api::error::{Code, Error};
use crate::api::state::Shared;
use crate::prompt::injection::vectors::settings::{Settings as VectorSettings, Source};
use crate::provider::backend::{Backend, Caching, Effort, Event, Reasoning, Request, Sampling};
use crate::provider::chat::connect::{Api, Client};
use crate::provider::chat::openrouter::embeddings::Embeddings;
use crate::store::characters::Characters;
use crate::store::index::CardProfile;
use crate::store::index::discover::{AiTagRecord, DiscoverStore};
use crate::store::index::vectors::{Item, Vectors};
use crate::store::settings::secrets::Service;

const EMBED_BATCH: usize = 32;
const RETAG_BATCH: usize = 5;
const META_EMBED_MODEL: &str = "embed_model";
const META_EMBED_SOURCE: &str = "embed_source";

/// Resolved embedding source, vector storage space key, and model identifier.
#[derive(Clone, Debug)]
pub struct ResolvedEmbed {
    pub source: Source,
    pub space: String,
    pub model: String,
}

fn configured_base(configured: &Source) -> (&'static str, String) {
    match configured {
        Source::OpenRouter { model } => ("openrouter", model.clone()),
        Source::OpenAi { model, .. } => ("openai", model.clone()),
        Source::Vllm { model, .. } => ("vllm", model.clone()),
        Source::Other(_) => ("openrouter", DEFAULT_EMBED_MODEL.to_owned()),
    }
}

fn apply_model(configured: Source, model: String) -> Source {
    match configured {
        Source::OpenRouter { .. } | Source::Other(_) => Source::OpenRouter { model },
        Source::OpenAi { url, .. } => Source::OpenAi { model, url },
        Source::Vllm { url, .. } => Source::Vllm { model, url },
    }
}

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

/// Which background enrichment job is currently active or ran last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = discover::JobKind)]
pub enum JobKind {
    Embed,
    Retag,
}

/// Live progress snapshot for Discover's background embedding or retagging job.
#[derive(Clone, Debug, Default, Serialize, ToSchema)]
#[schema(as = discover::JobStatus)]
pub struct JobStatus {
    pub running: bool,
    pub kind: Option<JobKind>,
    pub model: String,
    pub done: usize,
    pub total: usize,
    pub failed: usize,
    pub cancelled: bool,
    pub last_error: Option<String>,
}

/// Options for starting a full or incremental GLM-5.2 retagging job.
#[derive(Clone, Debug)]
pub struct RetagOptions {
    pub model: String,
    pub apply_mode: ApplyMode,
    pub only_missing: bool,
    pub max_card_chars: usize,
}

/// Tracks the single active background Discover enrichment job on [`Shared`].
#[derive(Debug, Default)]
pub struct DiscoverJobs {
    status: Mutex<JobStatus>,
    cancel: Mutex<Option<Arc<AtomicBool>>>,
}

impl DiscoverJobs {
    pub fn snapshot(&self) -> JobStatus {
        self.status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn cancel(&self) -> bool {
        let flag = self
            .cancel
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(flag) = flag {
            flag.store(true, Ordering::Relaxed);
            return true;
        }
        false
    }

    fn begin(&self, kind: JobKind, model: String, total: usize) -> Result<Arc<AtomicBool>, Error> {
        let mut status = self.status.lock().unwrap_or_else(PoisonError::into_inner);
        if status.running {
            return Err(Error::new(
                Code::Conflict,
                "a discover indexing job is already running: cancel it or wait for it to finish",
            ));
        }
        let flag = Arc::new(AtomicBool::new(false));
        *self.cancel.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&flag));
        *status = JobStatus {
            running: true,
            kind: Some(kind),
            model,
            done: 0,
            total,
            failed: 0,
            cancelled: false,
            last_error: None,
        };
        Ok(flag)
    }

    fn advance(&self, done: usize, failed: usize, error: Option<String>) {
        let mut status = self.status.lock().unwrap_or_else(PoisonError::into_inner);
        status.done += done;
        status.failed += failed;
        if let Some(err) = error {
            status.last_error = Some(err);
        }
    }

    fn finish(&self, cancelled: bool, error: Option<String>) {
        let mut status = self.status.lock().unwrap_or_else(PoisonError::into_inner);
        status.running = false;
        status.cancelled = cancelled;
        if let Some(err) = error {
            status.last_error = Some(err);
        }
        *self.cancel.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// Resolves which embedding source and model Discover uses. An explicit
/// non-empty `model_override` wins; `Some("")` forces the configured source's
/// model; `None` applies a persisted override only when it matches the current
/// configured source kind.
pub fn resolve_embed_source(
    shared: &Shared,
    model_override: Option<&str>,
) -> Result<ResolvedEmbed, Error> {
    let settings = shared.settings()?;
    let configured = VectorSettings::read(&settings).source;
    let (base_kind, base_model) = configured_base(&configured);

    let model = match model_override.map(str::trim) {
        Some("") => base_model,
        Some(custom) => custom.to_owned(),
        None => {
            let store = DiscoverStore::new(shared.data());
            let saved_kind = store.get_meta(META_EMBED_SOURCE).ok().flatten();
            let saved_model = store
                .get_meta(META_EMBED_MODEL)
                .ok()
                .flatten()
                .filter(|text| !text.trim().is_empty());
            match (saved_kind.as_deref(), saved_model) {
                (Some(kind), Some(saved)) if kind == base_kind => saved,
                _ => base_model,
            }
        }
    };

    let source = apply_model(configured, model.clone());
    let space = source.space();
    Ok(ResolvedEmbed {
        source,
        space,
        model,
    })
}

/// Starts a background job that embeds all pending (or all, if `force`) cards
/// into `_taverne/vectors.sqlite`.
pub async fn start_embed_job(
    shared: Shared,
    model_override: Option<String>,
    force: bool,
) -> Result<JobStatus, Error> {
    let settings = shared.settings()?;
    let (base_kind, base_model) = configured_base(&VectorSettings::read(&settings).source);
    let resolved = resolve_embed_source(&shared, model_override.as_deref())?;
    let client = shared
        .embeddings(&resolved.source)
        .map_err(|reason| Error::new(Code::BadRequest, reason))?;
    let cards = shared.index()?.card_profiles()?;
    let vectors = Vectors::new(shared.data());
    let existing = if force {
        HashSet::new()
    } else {
        let space = resolved.space.clone();
        vectors
            .run(move |store| store.hashes(&space, DISCOVER_COLLECTION))
            .await?
    };
    let pending: Vec<CardProfile> = cards
        .into_iter()
        .filter(|card| !card.profile.is_empty() && !existing.contains(&card.profile_hash))
        .collect();
    let total = pending.len();
    let jobs = shared.discover_jobs();
    let cancel = jobs.begin(JobKind::Embed, client.model().to_owned(), total)?;
    if let Some(raw) = model_override.as_deref().map(str::trim)
        && let Err(err) = persist_embed_override(shared.data(), base_kind, &base_model, raw)
    {
        jobs.finish(false, Some(err.to_string()));
        return Err(err.into());
    }
    let snapshot = jobs.snapshot();

    tokio::spawn(async move {
        run_embed_job(shared, client, resolved.space, pending, cancel).await;
    });
    Ok(snapshot)
}

fn persist_embed_override(
    data: &crate::store::data_dir::DataDir,
    base_kind: &str,
    base_model: &str,
    raw: &str,
) -> Result<(), crate::store::index::IndexError> {
    let store = DiscoverStore::new(data);
    if raw.is_empty() || raw == base_model {
        store.delete_meta(META_EMBED_MODEL)?;
        store.delete_meta(META_EMBED_SOURCE)?;
    } else {
        store.set_meta(META_EMBED_MODEL, raw)?;
        store.set_meta(META_EMBED_SOURCE, base_kind)?;
    }
    Ok(())
}

async fn run_embed_job(
    shared: Shared,
    client: Embeddings,
    space: String,
    pending: Vec<CardProfile>,
    cancel: Arc<AtomicBool>,
) {
    let jobs = shared.discover_jobs();
    let vectors = Vectors::new(shared.data());
    let mut cancelled = false;
    for batch in pending.chunks(EMBED_BATCH) {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let texts: Vec<String> = batch.iter().map(|card| card.profile.clone()).collect();
        match client.embed(&texts).await {
            Ok(embedded) => {
                let items: Vec<(Item, Vec<f32>)> = batch
                    .iter()
                    .zip(embedded)
                    .map(|(card, vector)| {
                        (
                            Item {
                                hash: card.profile_hash,
                                index: 0,
                                text: card.stem.clone(),
                            },
                            vector,
                        )
                    })
                    .collect();
                let model = space.clone();
                if let Err(err) = vectors
                    .run(move |store| store.insert(&model, DISCOVER_COLLECTION, &items))
                    .await
                {
                    jobs.finish(false, Some(err.to_string()));
                    return;
                }
                jobs.advance(batch.len(), 0, None);
            }
            Err(err) => {
                jobs.advance(0, batch.len(), Some(err.to_string()));
            }
        }
    }
    jobs.finish(cancelled, None);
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
        match tag_batch(&client, &options, &refs).await {
            Ok(parsed) => {
                let (saved, failed, err) = persist_batch(&shared, &store, batch, parsed, &options);
                jobs.advance(saved, failed, err);
            }
            Err(err) => {
                jobs.advance(0, batch.len(), Some(err));
            }
        }
    }
    jobs.finish(cancelled, None);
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
        max_tokens: Some(1_200),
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
    parse_retag_response(&text)
}

fn persist_batch(
    shared: &Shared,
    store: &DiscoverStore,
    batch: &[CardProfile],
    parsed: Vec<ParsedTagging>,
    options: &RetagOptions,
) -> (usize, usize, Option<String>) {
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

    let saved = records.len();
    let failed = batch.len().saturating_sub(saved);
    if let Err(err) = store.upsert_ai_tags(&records) {
        return (0, batch.len(), Some(err.to_string()));
    }
    (saved, failed, last_error)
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
