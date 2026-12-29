//! Discover recommender routes: ranked deck generation, persisted swipe
//! feedback + undo, OpenRouter card embeddings, and GLM-5.2 library retagging.

pub mod jobs;
pub mod taxonomy;

use std::collections::{HashMap, HashSet};

use axum::extract::{Path, State};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use self::jobs::{
    ApplyMode, JobStatus, RetagOptions, resolve_embed_source, start_embed_job, start_retag_job,
};
use self::taxonomy::{
    CostEstimate, DEFAULT_EMBED_MODEL, DEFAULT_MAX_CARD_CHARS, DEFAULT_RETAG_MODEL,
    DISCOVER_COLLECTION, estimate_costs,
};
use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::store::index::discover::{
    Action, DeckFilter, DeckMode, DiscoverStore, NewEvent, RankInput, rank_deck,
};
use crate::store::index::vectors::Vectors;
use crate::store::settings::tags;

/// Request body for fetching the next ranked batch of Discover cards.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[schema(as = discover::DeckRequest)]
#[serde(default, deny_unknown_fields)]
pub struct DeckRequest {
    pub filter: DeckFilter,
    pub mode: DeckMode,
    pub session_id: String,
    pub seed: u32,
    pub exclude: Vec<String>,
    pub limit: Option<usize>,
}

/// One ranked card entry returned by `POST /api/discover/deck`.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = discover::DeckCard)]
pub struct DeckCard {
    pub stem: String,
    pub score: f32,
    pub reason: String,
    pub ai_tags: Vec<String>,
    pub summary: String,
}

/// Ranked Discover deck slice plus metadata on active recommender signals.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = discover::DeckResponse)]
pub struct DeckResponse {
    pub cards: Vec<DeckCard>,
    pub total: usize,
    pub mode: DeckMode,
    pub embeddings_active: bool,
    pub ai_tags_active: bool,
}

/// Swipe action reported by the Discover deck UI.
#[derive(Clone, Copy, Debug, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = discover::EventAction)]
pub enum EventAction {
    Pass,
    Chat,
    Fav,
    Delete,
}

impl From<EventAction> for Action {
    fn from(value: EventAction) -> Self {
        match value {
            EventAction::Pass => Self::Pass,
            EventAction::Chat => Self::Chat,
            EventAction::Fav => Self::Fav,
            EventAction::Delete => Self::Delete,
        }
    }
}

/// Request body for recording a Discover swipe interaction.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = discover::RecordEvent)]
#[serde(deny_unknown_fields)]
pub struct RecordEvent {
    pub stem: String,
    pub action: EventAction,
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub dwell_ms: Option<i64>,
    #[serde(default)]
    pub scrolled: bool,
}

/// Confirmation returned when a Discover swipe event is recorded.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = discover::RecordedEvent)]
pub struct RecordedEvent {
    pub id: i64,
}

/// Confirmation returned when undoing a Discover swipe event.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = discover::UndoneEvent)]
pub struct UndoneEvent {
    pub undone: bool,
}

/// Confirmation returned when resetting Discover swipe history.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = discover::ResetResult)]
pub struct ResetResult {
    pub cleared: usize,
}

/// Library coverage, cost estimates, and active background job status.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = discover::Status)]
pub struct Status {
    pub total_cards: usize,
    pub embedded_cards: usize,
    pub ai_tagged_cards: usize,
    pub event_count: usize,
    pub embed_model: String,
    pub retag_model: String,
    pub estimate: CostEstimate,
    pub job: JobStatus,
}

/// Request body to start or resume card embedding generation.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[schema(as = discover::StartEmbed)]
#[serde(default, deny_unknown_fields)]
pub struct StartEmbed {
    pub model: Option<String>,
    pub force: bool,
}

/// Request body to start or resume GLM-5.2 library retagging.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[schema(as = discover::StartRetag)]
#[serde(default, deny_unknown_fields)]
pub struct StartRetag {
    pub model: Option<String>,
    pub apply_mode: ApplyMode,
    #[serde(default = "default_true")]
    pub only_missing: bool,
    pub max_card_chars: Option<usize>,
}

fn default_true() -> bool {
    true
}

/// Returns the next ranked batch of character stems for the Discover deck.
#[utoipa::path(
    post,
    path = "/discover/deck",
    operation_id = "discoverDeck",
    tag = "discover",
    request_body = DeckRequest,
    responses(
        (status = OK, description = "Ranked Discover candidates.", body = DeckResponse),
        (status = BAD_REQUEST, description = "Invalid request.", body = Failure),
    ),
)]
async fn deck(
    State(shared): State<Shared>,
    Json(asked): Json<DeckRequest>,
) -> Result<axum::Json<DeckResponse>, Error> {
    let index = shared.index()?;
    let cards = index.card_profiles()?;
    let engagement = index.chat_engagement()?;
    let ui_tags = ui_tag_names(&shared)?;
    let store = DiscoverStore::new(shared.data());
    let ai_tags = store.all_ai_tags()?;
    let events = store.active_events()?;
    let embeddings = load_embeddings(&shared)?;
    let excluded: HashSet<String> = asked.exclude.into_iter().collect();
    let limit = asked.limit.unwrap_or(24).clamp(1, 200);
    let seed = if asked.seed == 0 { 1 } else { asked.seed };

    let ranked = rank_deck(&RankInput {
        cards: &cards,
        engagement: &engagement,
        ui_tags: &ui_tags,
        ai_tags: &ai_tags,
        embeddings: &embeddings,
        events: &events,
        filter: asked.filter,
        mode: asked.mode,
        session_id: &asked.session_id,
        seed,
        excluded: &excluded,
        limit,
        now_ms: Timestamp::now().as_millisecond(),
    });

    Ok(axum::Json(DeckResponse {
        cards: ranked
            .cards
            .into_iter()
            .map(|item| DeckCard {
                stem: item.stem,
                score: item.score,
                reason: item.reason,
                ai_tags: item.ai_tags,
                summary: item.summary,
            })
            .collect(),
        total: ranked.total,
        mode: asked.mode,
        embeddings_active: !embeddings.is_empty(),
        ai_tags_active: !ai_tags.is_empty(),
    }))
}

/// Logs one Discover swipe interaction into durable storage.
#[utoipa::path(
    post,
    path = "/discover/events",
    operation_id = "recordDiscoverEvent",
    tag = "discover",
    request_body = RecordEvent,
    responses(
        (status = OK, description = "Recorded event id.", body = RecordedEvent),
        (status = BAD_REQUEST, description = "Invalid event.", body = Failure),
    ),
)]
async fn record_event(
    State(shared): State<Shared>,
    Json(asked): Json<RecordEvent>,
) -> Result<axum::Json<RecordedEvent>, Error> {
    if asked.stem.trim().is_empty() {
        return Err(Error::new(Code::BadRequest, "card stem cannot be empty"));
    }
    let store = DiscoverStore::new(shared.data());
    let id = store.record_event(&NewEvent {
        stem: asked.stem,
        action: asked.action.into(),
        session_id: asked.session_id,
        dwell_ms: asked.dwell_ms,
        scrolled: asked.scrolled,
        ts_ms: Timestamp::now().as_millisecond(),
    })?;
    Ok(axum::Json(RecordedEvent { id }))
}

/// Retracts a previously recorded Discover swipe event so Undo does not poison
/// taste weights or cooldowns.
#[utoipa::path(
    post,
    path = "/discover/events/{id}/undo",
    operation_id = "undoDiscoverEvent",
    tag = "discover",
    params(("id" = i64, Path, description = "The event id returned when the swipe was logged.")),
    responses((status = OK, description = "Whether the event was active and undone.", body = UndoneEvent)),
)]
async fn undo_event(
    State(shared): State<Shared>,
    Path(id): Path<i64>,
) -> Result<axum::Json<UndoneEvent>, Error> {
    let store = DiscoverStore::new(shared.data());
    let undone = store.undo_event(id)?;
    Ok(axum::Json(UndoneEvent { undone }))
}

/// Clears all persisted Discover swipe events without touching AI tags or embeddings.
#[utoipa::path(
    post,
    path = "/discover/reset",
    operation_id = "resetDiscoverEvents",
    tag = "discover",
    responses((status = OK, description = "How many swipe events were cleared.", body = ResetResult)),
)]
async fn reset_events(State(shared): State<Shared>) -> Result<axum::Json<ResetResult>, Error> {
    let cleared = DiscoverStore::new(shared.data()).clear_events()?;
    Ok(axum::Json(ResetResult { cleared }))
}

/// Reports recommender coverage, cost estimates, and active background job progress.
#[utoipa::path(
    get,
    path = "/discover/status",
    operation_id = "discoverStatus",
    tag = "discover",
    responses((status = OK, description = "Current Discover recommender status.", body = Status)),
)]
async fn status(State(shared): State<Shared>) -> Result<axum::Json<Status>, Error> {
    let cards = shared.index()?.card_profiles()?;
    let store = DiscoverStore::new(shared.data());
    let ai_tags = store.all_ai_tags()?;
    let events = store.active_events()?;
    let (source, space) = resolve_embed_source(&shared, None)?;
    let embed_model = match &source {
        crate::prompt::injection::vectors::settings::Source::OpenRouter { model }
        | crate::prompt::injection::vectors::settings::Source::OpenAi { model, .. }
        | crate::prompt::injection::vectors::settings::Source::Vllm { model, .. } => model.clone(),
        crate::prompt::injection::vectors::settings::Source::Other(_) => {
            DEFAULT_EMBED_MODEL.to_owned()
        }
    };
    let embedded_hashes = Vectors::new(shared.data())
        .hashes(&space, DISCOVER_COLLECTION)
        .unwrap_or_default();
    let embedded_cards = cards
        .iter()
        .filter(|card| embedded_hashes.contains(&card.profile_hash))
        .count();
    let ai_tagged_cards = cards
        .iter()
        .filter(|card| {
            ai_tags
                .get(&card.stem)
                .is_some_and(|rec| rec.profile_hash == card.profile_hash)
        })
        .count();
    let estimate = estimate_costs(&cards, &embedded_hashes, &ai_tags, DEFAULT_MAX_CARD_CHARS);

    Ok(axum::Json(Status {
        total_cards: cards.len(),
        embedded_cards,
        ai_tagged_cards,
        event_count: events.len(),
        embed_model,
        retag_model: DEFAULT_RETAG_MODEL.to_owned(),
        estimate,
        job: shared.discover_jobs().snapshot(),
    }))
}

/// Starts or resumes background embedding generation for all pending cards.
#[utoipa::path(
    post,
    path = "/discover/embed",
    operation_id = "startDiscoverEmbed",
    tag = "discover",
    request_body = StartEmbed,
    responses(
        (status = OK, description = "Started background embedding job.", body = JobStatus),
        (status = BAD_REQUEST, description = "No embedding provider or key available.", body = Failure),
        (status = CONFLICT, description = "Another Discover job is already running.", body = Failure),
    ),
)]
async fn embed(
    State(shared): State<Shared>,
    Json(asked): Json<StartEmbed>,
) -> Result<axum::Json<JobStatus>, Error> {
    Ok(axum::Json(start_embed_job(
        shared,
        asked.model,
        asked.force,
    )?))
}

/// Starts or resumes background GLM-5.2 library retagging.
#[utoipa::path(
    post,
    path = "/discover/retag",
    operation_id = "startDiscoverRetag",
    tag = "discover",
    request_body = StartRetag,
    responses(
        (status = OK, description = "Started background retagging job.", body = JobStatus),
        (status = BAD_REQUEST, description = "No chat provider or key available.", body = Failure),
        (status = CONFLICT, description = "Another Discover job is already running.", body = Failure),
    ),
)]
async fn retag(
    State(shared): State<Shared>,
    Json(asked): Json<StartRetag>,
) -> Result<axum::Json<JobStatus>, Error> {
    let options = RetagOptions {
        model: asked
            .model
            .unwrap_or_else(|| DEFAULT_RETAG_MODEL.to_owned()),
        apply_mode: asked.apply_mode,
        only_missing: asked.only_missing,
        max_card_chars: asked.max_card_chars.unwrap_or(DEFAULT_MAX_CARD_CHARS),
    };
    Ok(axum::Json(start_retag_job(shared, options)?))
}

/// Cancels any active Discover embedding or retagging background job.
#[utoipa::path(
    post,
    path = "/discover/jobs/cancel",
    operation_id = "cancelDiscoverJob",
    tag = "discover",
    responses((status = OK, description = "Current job status after requesting cancellation.", body = JobStatus)),
)]
async fn cancel_job(State(shared): State<Shared>) -> Result<axum::Json<JobStatus>, Error> {
    shared.discover_jobs().cancel();
    Ok(axum::Json(shared.discover_jobs().snapshot()))
}

fn load_embeddings(shared: &Shared) -> Result<HashMap<String, Vec<f32>>, Error> {
    let Ok((_, space)) = resolve_embed_source(shared, None) else {
        return Ok(HashMap::new());
    };
    Ok(Vectors::new(shared.data())
        .collection_vectors(&space, DISCOVER_COLLECTION)
        .unwrap_or_default())
}

fn ui_tag_names(shared: &Shared) -> Result<HashMap<String, Vec<String>>, Error> {
    let settings = shared.settings()?;
    let by_id: HashMap<String, String> = tags::all(&settings)
        .into_iter()
        .map(|tag| (tag.id, tag.name))
        .collect();
    let map = tags::map(&settings);
    let mut out = HashMap::new();
    for key in map.keys() {
        let Some(stem) = key.strip_suffix(".png") else {
            continue;
        };
        let names: Vec<String> = tags::of(&map, key)
            .into_iter()
            .filter_map(|id| by_id.get(&id).cloned())
            .collect();
        if !names.is_empty() {
            out.insert(stem.to_owned(), names);
        }
    }
    Ok(out)
}

/// Every route of the Discover recommender and AI enrichment tools.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(deck))
        .routes(routes!(record_event))
        .routes(routes!(undo_event))
        .routes(routes!(reset_events))
        .routes(routes!(status))
        .routes(routes!(embed))
        .routes(routes!(retag))
        .routes(routes!(cancel_job))
}
