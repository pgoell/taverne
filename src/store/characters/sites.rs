use std::sync::LazyLock;
use std::time::Duration;

use futures_util::StreamExt;
use regex::Regex;
use reqwest::redirect::{Attempt, Policy};
use reqwest::{Response, Url};
use serde_json::{Value, json};

use crate::format::card::{self, Card};
use crate::provider::http;

/// The sites a card is fetched from, each with its subdomains: the ones
/// SillyTavern 1.19.0's `/importURL` knows by name (except JanitorAI and
/// JannyAI, whose download API sits behind a Cloudflare challenge), and the
/// hosts its default `whitelistImportDomains` lists but `localhost`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/content-manager.js#L978>).
/// `charhub.io` serves Chub's pictures.
pub const HOSTS: [&str; 9] = [
    "chub.ai",
    "characterhub.org",
    "charhub.io",
    "pygmalion.chat",
    "aicharactercards.com",
    "realm.risuai.net",
    "cdn.discordapp.com",
    "files.catbox.moe",
    "raw.githubusercontent.com",
];

const GENERIC: [&str; 3] = [
    "cdn.discordapp.com",
    "files.catbox.moe",
    "raw.githubusercontent.com",
];

/// The most a download may carry, the most a card upload may.
const LARGEST_DOWNLOAD: usize = 64 * 1024 * 1024;
const REDIRECTS: usize = 5;
const TIMEOUT: Duration = Duration::from_secs(60);
const USER_AGENT: &str = "SillyTavern";

static UUID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}").expect("a pattern")
});
static RISU: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^https?://realm\.risuai\.net/character/([a-f0-9-]+)/?$").expect("a pattern")
});

/// Why a card could not be fetched from its URL.
#[derive(Debug, thiserror::Error)]
pub enum SiteError {
    #[error("{0:?} is no URL")]
    NotUrl(String),
    #[error("taverne fetches no card from {0:?}")]
    Refused(String),
    #[error("{0} names no character the site serves")]
    NoCharacter(String),
    #[error("the file is larger than the {limit}-byte limit")]
    TooLarge { limit: usize },
    #[error("{url}: {reason}")]
    Upstream { url: String, reason: String },
}

/// The card sites, reached over HTTPS, and only at [`HOSTS`]: a URL, and
/// every redirect and picture link a site answers with, is refused unless its
/// host is one of them.
#[derive(Clone, Debug)]
pub struct Sites {
    http: http::Client,
    origin: Option<Url>,
    max_download: usize,
}

impl Default for Sites {
    fn default() -> Self {
        Self::build(None, http::Policy::from_env())
    }
}

impl Sites {
    /// The card sites enforcing `policy` on outbound DNS and redirects.
    pub fn with_policy(policy: http::Policy) -> Self {
        Self::build(None, policy)
    }

    /// Every allowed host served by `origin` instead, such as
    /// `http://127.0.0.1:4000`, so that a test answers with recorded
    /// responses. A host outside [`HOSTS`] is still refused.
    pub fn served_by(origin: &str) -> Result<Self, SiteError> {
        let parsed = Url::parse(origin).map_err(|_| SiteError::NotUrl(origin.to_owned()))?;
        Ok(Self::build(Some(parsed), http::Policy::AllowPrivate))
    }

    /// Caps each downloaded file to at most `cap` bytes (never above the
    /// built-in download ceiling).
    #[must_use]
    pub fn with_max_download(mut self, cap: usize) -> Self {
        self.max_download = self.max_download.min(cap);
        self
    }

    fn build(origin: Option<Url>, policy: http::Policy) -> Self {
        let effective = if origin.is_some() {
            http::Policy::AllowPrivate
        } else {
            policy
        };
        let redirect = Policy::custom(move |attempt: Attempt<'_>| {
            if attempt.previous().len() >= REDIRECTS {
                attempt.error("too many redirects")
            } else if !allowed(attempt.url()) {
                attempt.stop()
            } else if let Err(blocked) = http::validate_url(attempt.url(), effective) {
                attempt.error(blocked)
            } else {
                attempt.follow()
            }
        });
        let http = http::Client::builder(effective)
            .redirect(redirect)
            .user_agent(USER_AGENT)
            .timeout(TIMEOUT)
            .build()
            .unwrap_or_else(|_| http::Client::with_policy(effective));
        Self {
            http,
            origin,
            max_download: LARGEST_DOWNLOAD,
        }
    }

    /// The card file the page at `url` offers, PNG or JSON, fetched the way
    /// SillyTavern's `/importURL` fetches it for the site the host names.
    pub async fn card(&self, url: &str) -> Result<Vec<u8>, SiteError> {
        let page = Url::parse(url.trim()).map_err(|_| SiteError::NotUrl(url.to_owned()))?;
        let host = page.host_str().unwrap_or_default().to_lowercase();
        if !matches!(page.scheme(), "http" | "https") || !listed(&host) {
            return Err(SiteError::Refused(host));
        }
        let site = |name: &str| host == name || host.ends_with(&format!(".{name}"));
        if site("pygmalion.chat") {
            self.pygmalion(&uuid(url)?).await
        } else if site("aicharactercards.com") {
            self.aicc(&page).await
        } else if site("chub.ai") || site("characterhub.org") {
            self.chub(&page).await
        } else if site("realm.risuai.net") {
            self.risu(url.trim()).await
        } else if GENERIC.contains(&host.as_str()) {
            self.get(page).await
        } else {
            Err(SiteError::NoCharacter(url.to_owned()))
        }
    }

    async fn pygmalion(&self, id: &str) -> Result<Vec<u8>, SiteError> {
        let address = format!("https://server.pygmalion.chat/api/export/character/{id}/v2");
        let answer: Value = self.json(self.get(link(&address)?).await?, &address)?;
        let character = answer
            .get("character")
            .filter(|found| found.is_object())
            .ok_or_else(|| upstream(&address, "the answer holds no character"))?;
        let avatar = character.pointer("/data/avatar").and_then(Value::as_str);
        let picture = match avatar.and_then(|found| Url::parse(found).ok()) {
            Some(found) => self.get(found).await.ok(),
            None => None,
        };
        Ok(packed(character, picture.as_deref()))
    }

    async fn aicc(&self, page: &Url) -> Result<Vec<u8>, SiteError> {
        let parts: Vec<&str> = page
            .path_segments()
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect();
        let [.., author, name] = parts.as_slice() else {
            return Err(SiteError::NoCharacter(page.to_string()));
        };
        let address =
            format!("https://aicharactercards.com/wp-json/pngapi/v1/image/{author}/{name}");
        self.get(link(&address)?).await
    }

    async fn chub(&self, page: &Url) -> Result<Vec<u8>, SiteError> {
        let id = chub_id(page).ok_or_else(|| SiteError::NoCharacter(page.to_string()))?;
        let address = format!("https://api.chub.ai/api/characters/{id}?full=true");
        let metadata: Value = self.json(self.get(link(&address)?).await?, &address)?;
        let node = metadata.get("node").unwrap_or(&Value::Null);
        let definition = node.get("definition").unwrap_or(&Value::Null);
        let field = |key: &str| definition.get(key).cloned().unwrap_or(Value::Null);
        let creator = id.split('/').next().unwrap_or_default();
        let raw = json!({
            "data": {
                "name": field("name"),
                "description": field("personality"),
                "personality": field("tavern_personality"),
                "scenario": field("scenario"),
                "first_mes": field("first_message"),
                "mes_example": field("example_dialogs"),
                "creator_notes": field("description"),
                "system_prompt": field("system_prompt"),
                "post_history_instructions": field("post_history_instructions"),
                "alternate_greetings": field("alternate_greetings"),
                "tags": node.get("topics").cloned().unwrap_or(Value::Null),
                "creator": creator,
                "character_version": "",
                "character_book": field("embedded_lorebook"),
                "extensions": field("extensions"),
            },
            "spec": "chara_card_v2",
            "spec_version": "2.0",
        });
        let avatar = node.get("max_res_url").and_then(Value::as_str);
        let picture = match avatar.and_then(|found| Url::parse(found).ok()) {
            Some(found) => self.get(found).await.ok(),
            None => None,
        };
        Ok(packed(&raw, picture.as_deref()))
    }

    async fn risu(&self, url: &str) -> Result<Vec<u8>, SiteError> {
        let id = RISU
            .captures(url)
            .map(|found| found[1].to_owned())
            .ok_or_else(|| SiteError::NoCharacter(url.to_owned()))?;
        let address =
            format!("https://realm.risuai.net/api/v1/download/png-v3/{id}?non_commercial=true");
        self.get(link(&address)?).await
    }

    async fn get(&self, url: Url) -> Result<Vec<u8>, SiteError> {
        if !allowed(&url) {
            return Err(SiteError::Refused(
                url.host_str().unwrap_or_default().to_owned(),
            ));
        }
        let address = url.to_string();
        let request = self
            .http
            .get_url(self.served(url))
            .map_err(|blocked| upstream(&address, &blocked.to_string()))?;
        read(send(request, &address).await?, &address, self.max_download).await
    }

    fn json(&self, bytes: Vec<u8>, address: &str) -> Result<Value, SiteError> {
        serde_json::from_slice(&bytes).map_err(|refused| upstream(address, &refused.to_string()))
    }

    fn served(&self, url: Url) -> Url {
        let Some(origin) = &self.origin else {
            return url;
        };
        let mut moved = origin.clone();
        moved.set_path(url.path());
        moved.set_query(url.query());
        moved
    }
}

fn link(address: &str) -> Result<Url, SiteError> {
    Url::parse(address).map_err(|_| SiteError::NotUrl(address.to_owned()))
}

fn listed(host: &str) -> bool {
    HOSTS
        .iter()
        .any(|name| host == *name || host.ends_with(&format!(".{name}")))
}

/// Whether taverne fetches `url`: over HTTPS, from a host of [`HOSTS`]. Both
/// a request and every redirect it is answered with must pass.
fn allowed(url: &Url) -> bool {
    url.scheme() == "https"
        && url
            .host_str()
            .is_some_and(|host| listed(&host.to_lowercase()))
}

fn uuid(url: &str) -> Result<String, SiteError> {
    UUID.find(url)
        .map(|found| found.as_str().to_owned())
        .ok_or_else(|| SiteError::NoCharacter(url.to_owned()))
}

/// The `<creator>/<project>` of a Chub character page, as SillyTavern's
/// `parseChubUrl` finds it. A lorebook page names no character.
fn chub_id(page: &Url) -> Option<String> {
    let parts: Vec<&str> = page
        .path_segments()?
        .filter(|part| !part.is_empty())
        .collect();
    match parts.as_slice() {
        [first, rest @ ..] if first.eq_ignore_ascii_case("characters") && rest.len() >= 2 => {
            Some(rest.join("/"))
        }
        [creator, project] if !creator.eq_ignore_ascii_case("lorebooks") => {
            Some(format!("{creator}/{project}"))
        }
        _ => None,
    }
}

/// The card in `picture` as a PNG card, or as JSON when there is no picture
/// or it is no PNG, which an import then puts into the default picture.
fn packed(raw: &Value, picture: Option<&[u8]>) -> Vec<u8> {
    let card = Card::from_value(raw);
    picture
        .and_then(|png| card::write(png, &card).ok())
        .unwrap_or_else(|| raw.to_string().into_bytes())
}

async fn send(request: reqwest::RequestBuilder, address: &str) -> Result<Response, SiteError> {
    let answer = request
        .send()
        .await
        .map_err(|refused| upstream(address, &refused.to_string()))?;
    if !answer.status().is_success() {
        return Err(upstream(address, &format!("answered {}", answer.status())));
    }
    Ok(answer)
}

async fn read(answer: Response, address: &str, limit: usize) -> Result<Vec<u8>, SiteError> {
    if answer
        .content_length()
        .is_some_and(|length| length > u64::try_from(limit).unwrap_or(u64::MAX))
    {
        return Err(SiteError::TooLarge { limit });
    }
    let mut bytes = Vec::new();
    let mut body = answer.bytes_stream();
    while let Some(piece) = body.next().await {
        let piece = piece.map_err(|refused| upstream(address, &refused.to_string()))?;
        if bytes.len().saturating_add(piece.len()) > limit {
            return Err(SiteError::TooLarge { limit });
        }
        bytes.extend_from_slice(&piece);
    }
    Ok(bytes)
}

fn upstream(address: &str, reason: &str) -> SiteError {
    SiteError::Upstream {
        url: address.to_owned(),
        reason: reason.to_owned(),
    }
}
