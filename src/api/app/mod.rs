use std::any::Any;
use std::convert::Infallible;
use std::sync::{Arc, LazyLock};

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, header};
use axum::middleware;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use futures_util::Stream;
use serde::Serialize;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::compression::CompressionLayer;
use tower_http::compression::predicate::{DefaultPredicate, NotForContentType, Predicate};
use tower_http::trace::{DefaultOnResponse, TraceLayer};
use tracing::{Level, error, info_span};
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, panic_reason};
use crate::api::guard::{self, Hosts};
use crate::api::routes;
use crate::api::state::Shared;
use crate::store::data_dir::changes::{Change, Note};

/// The built frontend, served beside the API when a folder holds it.
pub mod pages;
pub(crate) mod pictures;

use pages::Pages;

/// How the server is doing. There is one answer: a server that is not up
/// answers nothing at all.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The server is up and answering.
    Ok,
}

/// The answer to a health check.
#[derive(Debug, Serialize, ToSchema)]
pub struct Health {
    status: Status,
}

/// Answers while the server is up.
///
/// A reverse proxy or a container runtime probes this to tell whether taverne
/// is answering yet.
#[utoipa::path(
    get,
    path = "/health",
    operation_id = "health",
    tag = "server",
    responses((status = OK, description = "The server is up.", body = Health)),
)]
async fn health() -> axum::Json<Health> {
    axum::Json(Health { status: Status::Ok })
}

/// Sends every change to the data folder as it happens, whoever made it:
/// another device, another tab, SillyTavern on the same folder, or a hand
/// edit; and each reply as it arrives.
///
/// The stream is `text/event-stream`, one unnamed event per `Change`. Every
/// change but `replying` and `resync` carries an `id`; a client that
/// reconnects names the last one in `Last-Event-ID`, as `EventSource` does,
/// and is sent what it missed, or `resync` when that is no longer kept.
#[utoipa::path(
    get,
    path = "/events",
    operation_id = "events",
    tag = "server",
    params(("Last-Event-ID" = Option<String>, Header, description = "The `id` of the last change this client was sent.")),
    responses((status = OK, description = "The changes, as server-sent events.", content_type = "text/event-stream", body = Change)),
)]
async fn events(
    State(shared): State<Shared>,
    headers: HeaderMap,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let after = headers
        .get("last-event-id")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse().ok());
    let feed = shared.changes().subscribe(after);
    let stream = futures_util::stream::unfold(feed, |mut feed| async move {
        let note = feed.next().await?;
        Some((Ok(event(&note)), feed))
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

fn event(note: &Note) -> Event {
    let event = Event::default()
        .json_data(&note.change)
        .unwrap_or_else(|_| Event::default().data("{\"kind\":\"resync\"}"));
    match note.id {
        Some(id) => event.id(id.to_string()),
        None => event,
    }
}

/// taverne's own API. It is not SillyTavern's: it has taverne's resources and
/// plain verbs over them, and the frontend is written against it.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "taverne",
        license(name = "FSL-1.1-ALv2", identifier = "FSL-1.1-ALv2"),
        description = "taverne's HTTP API. It serves one user and trusts no \
            header for who is asking, so it listens on localhost or a container \
            network and the reverse proxy in front of it asks for the login. \
            A request that changes something and comes from another site's \
            page, by its `Sec-Fetch-Site` or `Origin`, answers `forbidden`, \
            and one whose body is `text/plain`, a form or multipart answers \
            `bad_request`, so a raw upload comes as \
            `application/octet-stream` or its own media type. A request \
            for a host name taverne does not answer to, which are the \
            loopback names and those `TAVERNE_HOSTS` lists, answers \
            `forbidden` too. \
            Every failed answer, whatever the route, carries the `Failure` \
            shape with a `code` to branch on.",
    ),
    components(schemas(Failure)),
    tags(
        (name = "server", description = "The server itself."),
        (name = "characters", description = "The characters, their cards and pictures, and how much each was chatted with."),
        (name = "tags", description = "The tags and tag folders of the character list."),
        (name = "chats", description = "The chats of each card, and their messages. \
            Every change names the revision the chat was read at, and a chat \
            that changed since answers `conflict`."),
        (name = "groups", description = "The groups of characters and their chats. \
            A group's chats lie in one folder with every other group's, and each \
            is named in the `chats` of the group it belongs to."),
        (name = "attachments", description = "The pictures, videos, sounds and files messages carry, \
            at the URL a message's `extra` names each by."),
        (name = "personas", description = "The personas the user writes as."),
        (name = "backgrounds", description = "The pictures a chat is shown on."),
        (name = "media", description = "What messages may show: whether they load pictures, \
            sound and video from another origin, and which cards settle that for themselves."),
        (name = "presets", description = "The chat completion presets."),
        (name = "quick-replies", description = "The quick reply sets, and which of them each chat shows. \
            A set list is read and written whole, in the order its buttons are \
            drawn in, for every chat, one character or one chat."),
        (name = "scripts", description = "STscript: running one in a chat, the effects a run \
            asks its client for, and the commands a command input completes against. \
            A run streams what it does, and suspends on an effect that returns a value \
            until the client answers it."),
        (name = "worlds", description = "The lorebooks, and what each is linked to."),
        (name = "connection", description = "The chat completion provider replies come from."),
        (name = "models", description = "The models a chat can be sent to."),
        (name = "keys", description = "The provider API key, set and never read back."),
        (name = "vectors", description = "Vector storage: its settings, and the Data Bank files \
            whose chunks chats draw on."),
        (name = "discover", description = "Discover swipe-deck recommender: ranked cards, \
            persisted feedback, card embeddings, and AI retagging."),
        (name = "speech", description = "Speech: which voice reads a message aloud and how the \
            text is shaped first. The browser speaks and listens, so only the settings are here."),
        (name = "translate", description = "Translation: its settings and keys, a text, and a \
            message's translation in `extra.display_text`."),
        (name = "caption", description = "Captioning: what an uploaded picture holds, said by a model \
            that can see it, so that the model answering the chat knows."),
        (name = "expressions", description = "Character expressions: the sprites of each \
            character, the settings, and what a message classifies as."),
        (name = "images", description = "Image generation: its settings, the models that draw, \
            and drawing a picture into a chat."),
    ),
)]
struct Description;

fn version() -> &'static str {
    option_env!("TAVERNE_VERSION")
        .filter(|value| !value.is_empty())
        .unwrap_or(env!("CARGO_PKG_VERSION"))
}

/// Axum's built-in body limit for routes without an explicit upload cap.
const DEFAULT_BODY_LIMIT: usize = 2 * 1024 * 1024;

fn parts(max_upload: Option<usize>) -> (Router<Shared>, utoipa::openapi::OpenApi) {
    let (router, mut api) = OpenApiRouter::with_openapi(Description::openapi())
        .nest("/api", under_api(max_upload))
        .split_for_parts();
    api.info.version = version().to_owned();
    (router, api)
}

fn under_api(max_upload: Option<usize>) -> OpenApiRouter<Shared> {
    let base = OpenApiRouter::new()
        .routes(routes!(health))
        .routes(routes!(events))
        .merge(routes::characters::cards::routes(max_upload))
        .merge(routes::characters::pictures::routes(max_upload))
        .merge(routes::characters::imports::routes(max_upload))
        .merge(routes::characters::tags::routes())
        .merge(routes::characters::stats::routes())
        .merge(routes::characters::groups::routes())
        .merge(routes::settings::routes(max_upload))
        .merge(routes::presets::routes())
        .merge(routes::presets::quick_replies::routes())
        .merge(routes::worlds::routes())
        .merge(routes::chats::routes(max_upload))
        .merge(routes::backgrounds::routes(max_upload))
        .merge(routes::provider::connection::chosen::routes())
        .merge(routes::provider::connection::text::routes())
        .merge(routes::provider::connection::models::routes())
        .merge(routes::provider::connection::keys::routes())
        .merge(routes::provider::connection::oauth::routes())
        .merge(routes::provider::vectors::routes())
        .merge(routes::provider::discover::routes())
        .merge(routes::provider::data_bank::routes())
        .merge(routes::provider::connection::profiles::routes())
        .merge(routes::provider::extensions::routes(max_upload));
    match max_upload {
        Some(cap) => base.layer(guard::body_limit(DEFAULT_BODY_LIMIT, Some(cap))),
        None => base,
    }
}

static DOCUMENT: LazyLock<String> = LazyLock::new(|| {
    let (_, description) = parts(None);
    let mut json = description
        .to_pretty_json()
        .expect("an OpenAPI document serializes");
    json.push('\n');
    json
});

/// taverne's OpenAPI description, matching `openapi.json` at the root of the
/// repository byte for byte except `info.version`, which a release build sets
/// from `TAVERNE_VERSION`. `taverne openapi` writes that file and
/// `GET /api/openapi.json` serves this, so the file, the running server and
/// the code it came from cannot drift apart.
pub fn document() -> &'static str {
    &DOCUMENT
}

async fn describe() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "application/json")], document())
}

async fn unknown() -> Error {
    Error::new(Code::NotFound, "no route answers here")
}

fn panicked(panic: Box<dyn Any + Send + 'static>) -> Response {
    error!(reason = panic_reason(&*panic), "a route panicked");
    Error::new(Code::Internal, "the server failed to answer").into_response()
}

/// `routes` under the layers every answer passes through: a write another
/// site's page sent is refused before any route sees it (see
/// [`guard::same_origin`]), a route that panics
/// answers [`Code::Internal`] and leaves its reason in the log instead of the
/// answer, a route that is not there answers [`Code::NotFound`], and each
/// request leaves one log line with its method, path, status and how long it
/// took, and nothing it carried.
pub fn wrap(routes: Router) -> Router {
    layered(routes.fallback(unknown))
}

/// Tower's default rules, plus no compression for archives, video and audio,
/// whose bytes are already compressed.
fn compressible() -> impl Predicate {
    DefaultPredicate::new()
        .and(NotForContentType::const_new("application/zip"))
        .and(NotForContentType::const_new("video/"))
        .and(NotForContentType::const_new("audio/"))
}

fn layered(routes: Router) -> Router {
    routes
        .layer(middleware::from_fn(guard::same_origin))
        .layer(CompressionLayer::new().compress_when(compressible()))
        .layer(CatchPanicLayer::custom(panicked))
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(|request: &Request| {
                    info_span!(
                        "request",
                        method = %request.method(),
                        path = request.uri().path(),
                    )
                })
                .on_request(())
                .on_response(DefaultOnResponse::new().level(Level::INFO)),
        )
}

/// taverne's HTTP app: every route under `/api`, each working on `shared`, the
/// OpenAPI document that describes them at `/api/openapi.json`, [`wrap`]
/// around the lot, and outside it the refusal of a host name not in `hosts`,
/// which logs a warning of its own.
pub fn router(shared: Shared, hosts: Hosts) -> Router {
    known(wrap(api(shared)), hosts)
}

/// [`router`], and `pages` at every path that is not under `/api`. A path
/// under `/api` that no route answers stays [`Code::NotFound`].
pub fn site(shared: Shared, hosts: Hosts, pages: Pages) -> Router {
    let page = move |request: Request| async move {
        let path = request.uri().path();
        if path == "/api" || path.starts_with("/api/") {
            unknown().await.into_response()
        } else {
            pages.answer(request).await
        }
    };
    known(layered(api(shared).fallback(page)), hosts)
}

fn api(shared: Shared) -> Router {
    let (routes, _) = parts(shared.max_upload_bytes());
    routes
        .with_state(shared)
        .route("/api/openapi.json", get(describe))
}

fn known(app: Router, hosts: Hosts) -> Router {
    app.layer(middleware::from_fn_with_state(
        Arc::new(hosts),
        guard::known_host,
    ))
}
