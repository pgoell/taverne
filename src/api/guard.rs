use std::net::IpAddr;
use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use tracing::warn;

use crate::api::error::{Code, Error};

const LOOPBACK: &[&str] = &["localhost", "127.0.0.1", "[::1]"];

const SAME_ORIGIN: &[&str] = &["same-origin", "none"];

/// The media types a page may send to another site without the browser
/// asking it first.
///
/// <https://fetch.spec.whatwg.org/#cors-safelisted-request-header>
const UNASKED: &[&str] = &[
    "text/plain",
    "application/x-www-form-urlencoded",
    "multipart/form-data",
];

/// Lets a request through to the routes unless it would change something and
/// another site's page sent it.
///
/// A request that only reads always passes. One that writes is refused as
/// [`Code::Forbidden`] when its `Sec-Fetch-Site` says another site sent it,
/// or, from a browser that sends no `Sec-Fetch-Site`, when its `Origin` names
/// another host than the one it was sent to. A request with neither header
/// comes from no browser, and passes. A write whose body comes as a media type
/// a page may send unasked, or with no media type at all, is refused as
/// [`Code::BadRequest`], so a page the browser does not tell taverne about
/// cannot write either.
///
/// It follows the check Go's `net/http.CrossOriginProtection` makes:
/// <https://pkg.go.dev/net/http#CrossOriginProtection>
/// Caps a route's body size limit to `cap` when configured, never raising it
/// above `route_default`.
pub(crate) fn body_limit(route_default: usize, cap: Option<usize>) -> DefaultBodyLimit {
    DefaultBodyLimit::max(cap.map_or(route_default, |cap| cap.min(route_default)))
}

pub(crate) async fn same_origin(request: Request, next: Next) -> Response {
    match refusal(&request) {
        Some(refused) => refused.into_response(),
        None => {
            let response = next.run(request).await;
            if response.status() == StatusCode::PAYLOAD_TOO_LARGE
                && response
                    .headers()
                    .get(header::CONTENT_TYPE)
                    .and_then(|kind| kind.to_str().ok())
                    .is_none_or(|kind| !kind.starts_with("application/json"))
            {
                return Error::new(
                    Code::PayloadTooLarge,
                    "request body exceeds the upload size limit",
                )
                .into_response();
            }
            response
        }
    }
}

fn refusal(request: &Request) -> Option<Error> {
    if request.method().is_safe() {
        return None;
    }
    let headers = request.headers();
    if from_another_site(headers, request.uri().authority().map(|a| a.as_str())) {
        return Some(Error::new(
            Code::Forbidden,
            "a page of another site cannot change anything here",
        ));
    }
    if unasked(headers) || untyped(headers) {
        return Some(Error::new(
            Code::BadRequest,
            "send the body as application/octet-stream or its own media type, \
             not untyped, as text/plain, a form or multipart",
        ));
    }
    None
}

fn from_another_site(headers: &HeaderMap, authority: Option<&str>) -> bool {
    if let Some(site) = headers.get("sec-fetch-site") {
        return !SAME_ORIGIN.iter().any(|same| site == same);
    }
    let Some(origin) = headers.get(header::ORIGIN) else {
        return false;
    };
    let host = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok())
        .or(authority);
    match (host_of(origin), host) {
        (Some(origin), Some(host)) => !origin.eq_ignore_ascii_case(host),
        _ => true,
    }
}

fn host_of(origin: &HeaderValue) -> Option<&str> {
    let origin = origin.to_str().ok()?;
    origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
}

fn unasked(headers: &HeaderMap) -> bool {
    let Some(kind) = headers
        .get(header::CONTENT_TYPE)
        .and_then(|kind| kind.to_str().ok())
    else {
        return false;
    };
    let essence = kind.split(';').next().unwrap_or_default().trim();
    UNASKED
        .iter()
        .any(|plain| essence.eq_ignore_ascii_case(plain))
}

fn untyped(headers: &HeaderMap) -> bool {
    if headers.contains_key(header::CONTENT_TYPE) {
        return false;
    }
    let sized = headers
        .get(header::CONTENT_LENGTH)
        .is_some_and(|length| length != "0");
    sized || headers.contains_key(header::TRANSFER_ENCODING)
}

/// The host names taverne answers to: `localhost`, `127.0.0.1` and `[::1]`
/// always, and the names it was given on top.
///
/// A page whose own name an attacker points at taverne's address is
/// same-origin with itself, so [`same_origin`] lets it through; only the name
/// in `Host` tells it apart. This is the defence against DNS rebinding:
/// <https://en.wikipedia.org/wiki/DNS_rebinding#Protection>
#[derive(Clone, Debug)]
pub struct Hosts {
    names: Vec<String>,
}

impl Default for Hosts {
    fn default() -> Self {
        Self::new(std::iter::empty::<&str>())
    }
}

impl Hosts {
    /// The loopback names and `names`, each a host name or IP address, such as
    /// the name the reverse proxy serves taverne under. A port on a name is
    /// dropped, as it is from `Host`, and an IPv6 address may come with or
    /// without its brackets.
    pub fn new(names: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        let given = names
            .into_iter()
            .map(|name| comparable(without_port(&bracketed(name.as_ref().trim()))))
            .filter(|name| !name.is_empty());
        let mut names: Vec<String> = LOOPBACK.iter().map(|name| (*name).to_owned()).collect();
        names.extend(given);
        Self { names }
    }

    /// The same names and `ip` too, the address taverne listens on, unless it
    /// is the unspecified address that stands for every interface.
    #[must_use]
    pub fn with_address(mut self, ip: IpAddr) -> Self {
        if !ip.is_unspecified() {
            self.names.push(match ip {
                IpAddr::V4(v4) => v4.to_string(),
                IpAddr::V6(v6) => format!("[{v6}]"),
            });
        }
        self
    }

    pub(crate) fn allows(&self, host: &str) -> bool {
        let name = comparable(without_port(host));
        self.names.contains(&name)
    }
}

fn bracketed(name: &str) -> String {
    match name.parse::<std::net::Ipv6Addr>() {
        Ok(v6) => format!("[{v6}]"),
        Err(_) => name.to_owned(),
    }
}

fn without_port(host: &str) -> &str {
    if host.starts_with('[') {
        return host.find(']').map_or(host, |end| &host[..=end]);
    }
    host.rsplit_once(':').map_or(host, |(name, _)| name)
}

fn comparable(name: &str) -> String {
    name.trim_end_matches('.').to_ascii_lowercase()
}

/// Refuses as [`Code::Forbidden`] a request whose `Host` is no name in
/// `hosts`, read or write. A request with no `Host` comes from no browser,
/// and passes.
pub(crate) async fn known_host(
    State(hosts): State<Arc<Hosts>>,
    mut request: Request,
    next: Next,
) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .map(|host| host.to_str().unwrap_or_default().to_owned())
        .or_else(|| request.uri().authority().map(|a| a.as_str().to_owned()));
    match host {
        Some(host) if !hosts.allows(&host) => {
            warn!(%host, "refused a request for a host name taverne does not answer to; TAVERNE_HOSTS lists the names it does");
            Error::new(Code::Forbidden, "taverne does not answer to this host name").into_response()
        }
        _ => {
            request.extensions_mut().insert(hosts);
            next.run(request).await
        }
    }
}
