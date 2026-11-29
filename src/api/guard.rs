use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::api::error::{Code, Error};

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
/// a page may send unasked is refused as [`Code::BadRequest`], so a page the
/// browser does not tell taverne about cannot write either.
///
/// It follows the check Go's `net/http.CrossOriginProtection` makes:
/// <https://pkg.go.dev/net/http#CrossOriginProtection>
pub(crate) async fn same_origin(request: Request, next: Next) -> Response {
    match refusal(&request) {
        Some(refused) => refused.into_response(),
        None => next.run(request).await,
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
    if unasked(headers) {
        return Some(Error::new(
            Code::BadRequest,
            "send the body as application/octet-stream or its own media type, \
             not as text/plain, a form or multipart",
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
