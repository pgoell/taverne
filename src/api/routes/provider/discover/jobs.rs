use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::taxonomy::{DEFAULT_EMBED_MODEL, DISCOVER_COLLECTION};
use crate::api::error::{Code, Error};
use crate::api::state::Shared;
use crate::prompt::injection::vectors::settings::{Settings as VectorSettings, Source};
use crate::provider::chat::openrouter::embeddings::Embeddings;
use crate::store::index::CardProfile;
use crate::store::index::discover::DiscoverStore;
use crate::store::index::vectors::{Item, Vectors};

const EMBED_BATCH: usize = 32;
const EMBED_ATTEMPTS: usize = 2;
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

    pub(super) fn begin(
        &self,
        kind: JobKind,
        model: String,
        total: usize,
    ) -> Result<Arc<AtomicBool>, Error> {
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

    pub(super) fn advance(&self, done: usize, failed: usize, error: Option<String>) {
        let mut status = self.status.lock().unwrap_or_else(PoisonError::into_inner);
        status.done += done;
        status.failed += failed;
        if let Some(err) = error {
            status.last_error = Some(err);
        }
    }

    pub(super) fn finish(&self, cancelled: bool, error: Option<String>) {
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
        match embed_with_retry(&client, &texts, &cancel).await {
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
                if cancel.load(Ordering::Relaxed) {
                    cancelled = true;
                    break;
                }
                jobs.advance(0, batch.len(), Some(err));
            }
        }
    }
    jobs.finish(cancelled, None);
}

async fn embed_with_retry(
    client: &Embeddings,
    texts: &[String],
    cancel: &AtomicBool,
) -> Result<Vec<Vec<f32>>, String> {
    let mut last_err = String::new();
    for attempt in 0..EMBED_ATTEMPTS {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".to_owned());
        }
        match client.embed(texts).await {
            Ok(vectors) => return Ok(vectors),
            Err(err) => {
                last_err = err.to_string();
                if attempt + 1 < EMBED_ATTEMPTS {
                    tokio::time::sleep(Duration::from_millis(800)).await;
                }
            }
        }
    }
    Err(last_err)
}
