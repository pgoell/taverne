use std::net::Ipv6Addr;
use std::sync::Arc;

use axum::Extension;
use axum::extract::State;
use axum::http::{HeaderMap, header};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::error::{Code, Error, Failure, Json};
use crate::api::guard::Hosts;
use crate::api::routes::provider::connection::keys::{self, Shown};
use crate::api::state::Shared;
use crate::provider::chat::openrouter::oauth::{self, DEFAULT_LABEL};
use crate::store::settings::secrets::{Secrets, Service};

/// Parameters to begin an OpenRouter OAuth PKCE flow.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = oauth::Start)]
pub struct Start {
    /// The settings URL on this origin where OpenRouter redirects back after
    /// approval, such as `http://localhost:8000/settings?section=connection`.
    pub callback_url: String,
    /// Optional label kept in SillyTavern's `secrets.json` for the minted key;
    /// defaults to `OpenRouter OAuth`.
    #[serde(default)]
    pub label: Option<String>,
}

/// The OpenRouter authorization URL to redirect the browser to.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = oauth::Started)]
pub struct Started {
    pub authorize_url: String,
}

/// Callback parameters returned by OpenRouter after user consent.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = oauth::Exchange)]
pub struct Exchange {
    /// The single-use authorization code OpenRouter appended to `callback_url`.
    pub code: String,
    /// The opaque state token OpenRouter echoed back from the start request.
    pub state: String,
    /// Optional label overriding the one chosen when starting the flow.
    #[serde(default)]
    pub label: Option<String>,
}

/// Starts an OpenRouter OAuth PKCE flow and keeps the `code_verifier` on the
/// server so the browser never handles it or the resulting API key.
#[utoipa::path(
    post,
    path = "/keys/openrouter/oauth/start",
    tag = "keys",
    operation_id = "startOpenRouterOAuth",
    request_body = Start,
    responses(
        (status = OK, description = "The OpenRouter authorization URL to open.", body = Started),
        (status = BAD_REQUEST, description = "The callback URL is invalid or points to another origin.", body = Failure),
    ),
)]
async fn start(
    State(shared): State<Shared>,
    hosts: Option<Extension<Arc<Hosts>>>,
    headers: HeaderMap,
    Json(given): Json<Start>,
) -> Result<axum::Json<Started>, Error> {
    let default_hosts = Hosts::default();
    let allowed = hosts
        .as_ref()
        .map_or(&default_hosts, |Extension(hosts)| hosts.as_ref());
    let callback_url = validate_callback_url(&given.callback_url, allowed, &headers)?;
    let label = clean_label(given.label.as_deref()).unwrap_or(DEFAULT_LABEL);
    let authorize_url = shared.openrouter_oauth().begin(&callback_url, label);
    Ok(axum::Json(Started { authorize_url }))
}

/// Finishes an OpenRouter OAuth PKCE flow by exchanging `code` server-side
/// using the stored `code_verifier`, saving the returned key into
/// `secrets.json`, and returning only masked key metadata.
#[utoipa::path(
    post,
    path = "/keys/openrouter/oauth/exchange",
    tag = "keys",
    operation_id = "finishOpenRouterOAuth",
    request_body = Exchange,
    responses(
        (status = OK, description = "The OpenRouter keys, masked.", body = Shown),
        (status = BAD_REQUEST, description = "The code or state is missing, expired, or already used.", body = Failure),
        (status = BAD_GATEWAY, description = "OpenRouter rejected the exchange or could not be reached.", body = Failure),
    ),
)]
async fn finish(
    State(shared): State<Shared>,
    Json(given): Json<Exchange>,
) -> Result<axum::Json<Shown>, Error> {
    let code = given.code.trim();
    let state = given.state.trim();
    if code.is_empty() || state.is_empty() {
        return Err(Error::new(
            Code::BadRequest,
            "the OpenRouter callback is missing its code or state: try connecting again",
        ));
    }
    let Some((verifier, started_label)) = shared.openrouter_oauth().take(state) else {
        return Err(Error::new(
            Code::BadRequest,
            "the OpenRouter sign-in session expired or was already used: start connecting again",
        ));
    };
    let key = oauth::exchange_with_policy(
        shared.openrouter_base(),
        code,
        &verifier,
        shared.outbound_policy(),
    )
    .await
    .map_err(|error| match error {
        oauth::OAuthError::Blocked(_) => Error::new(Code::BadRequest, error.to_string()),
        other => Error::new(Code::Upstream, other.to_string()),
    })?;
    let label = clean_label(given.label.as_deref()).unwrap_or(&started_label);
    Secrets::change::<_, Error>(shared.data(), |secrets| {
        secrets.add(&Service::OpenRouter.name(), key.secret(), label);
        Ok(())
    })?;
    keys::shown(&shared, Service::OpenRouter)
}

fn clean_label(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|label| !label.is_empty())
}

fn validate_callback_url(raw: &str, hosts: &Hosts, headers: &HeaderMap) -> Result<String, Error> {
    let url = raw.trim();
    if url.is_empty()
        || url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '#' || c == '\\')
    {
        return Err(bad_callback(
            "callback_url must be a valid http or https URL",
        ));
    }
    let (scheme, after_scheme) = split_scheme(url)?;
    let (authority, rest) = split_authority(after_scheme)?;
    validate_authority(authority)?;
    if !hosts.allows(authority) {
        return Err(bad_callback("callback_url host is not allowed by taverne"));
    }
    check_origin(scheme, authority, headers)?;
    let (path, section) = validate_path_and_query(rest)?;
    Ok(match section {
        Some(section) => format!("{scheme}://{authority}{path}?section={section}"),
        None => format!("{scheme}://{authority}{path}"),
    })
}

fn split_scheme(url: &str) -> Result<(&'static str, &str), Error> {
    let Some((scheme, rest)) = url.split_once("://") else {
        return Err(bad_callback("callback_url must be an http or https URL"));
    };
    if scheme.eq_ignore_ascii_case("https") {
        Ok(("https", rest))
    } else if scheme.eq_ignore_ascii_case("http") {
        Ok(("http", rest))
    } else {
        Err(bad_callback("callback_url must be an http or https URL"))
    }
}

fn split_authority(after_scheme: &str) -> Result<(&str, &str), Error> {
    let Some(slash) = after_scheme.find('/') else {
        return Err(bad_callback("callback_url must point to /settings"));
    };
    let authority = &after_scheme[..slash];
    let rest = &after_scheme[slash..];
    if authority.is_empty() || authority.contains(['@', '?', '%']) {
        return Err(bad_callback("callback_url has an invalid host"));
    }
    Ok((authority, rest))
}

fn validate_authority(authority: &str) -> Result<(), Error> {
    if let Some(after_bracket) = authority.strip_prefix('[') {
        let Some((addr, tail)) = after_bracket.split_once(']') else {
            return Err(bad_callback("callback_url has an invalid IPv6 host"));
        };
        if addr.parse::<Ipv6Addr>().is_err() {
            return Err(bad_callback("callback_url has an invalid IPv6 host"));
        }
        return validate_port_tail(tail);
    }
    let (host, tail) = match authority.find(':') {
        Some(colon) => (&authority[..colon], &authority[colon..]),
        None => (authority, ""),
    };
    if host.is_empty()
        || !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
    {
        return Err(bad_callback("callback_url has an invalid host"));
    }
    validate_port_tail(tail)
}

fn validate_port_tail(tail: &str) -> Result<(), Error> {
    if tail.is_empty() {
        return Ok(());
    }
    let Some(port) = tail.strip_prefix(':') else {
        return Err(bad_callback("callback_url has an invalid port"));
    };
    match port.parse::<u16>() {
        Ok(value) if value > 0 => Ok(()),
        _ => Err(bad_callback("callback_url has an invalid port")),
    }
}

fn check_origin(scheme: &str, authority: &str, headers: &HeaderMap) -> Result<(), Error> {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return Ok(());
    };
    let Ok(origin) = origin.to_str() else {
        return Err(bad_callback("request Origin header is invalid"));
    };
    let callback_origin = format!("{scheme}://{authority}");
    if !callback_origin.eq_ignore_ascii_case(origin) {
        return Err(bad_callback("callback_url must match the page origin"));
    }
    Ok(())
}

fn validate_path_and_query(rest: &str) -> Result<(&str, Option<&str>), Error> {
    let (path, query) = match rest.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (rest, None),
    };
    if path != "/settings" {
        return Err(bad_callback("callback_url must point to /settings"));
    }
    let Some(query) = query else {
        return Ok((path, None));
    };
    let Some(section) = query.strip_prefix("section=") else {
        return Err(bad_callback(
            "callback_url may only carry a section query parameter",
        ));
    };
    if section.is_empty()
        || !section
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(bad_callback(
            "callback_url has an invalid section parameter",
        ));
    }
    Ok((path, Some(section)))
}

fn bad_callback(message: &str) -> Error {
    Error::new(Code::BadRequest, message)
}

/// The routes for OpenRouter OAuth PKCE sign-in.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(start))
        .routes(routes!(finish))
}
