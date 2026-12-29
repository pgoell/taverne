//! Pictures from an OpenRouter model whose output modalities include `image`,
//! as SillyTavern's `/api/openrouter/image/generate` and `/api/openrouter/
//! models/image` ask for them
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/openrouter.js>).

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use crate::provider::chat::openrouter::client::REFERER;
use crate::provider::error::ProviderError;
use crate::provider::http;
use crate::provider::key::Key;

/// The aspect ratios a request may name, which SillyTavern snaps the settings'
/// width and height to with its `stability` set, the one it passes for
/// OpenRouter in `generateOpenRouterImage`.
const RATIOS: [(&str, f64); 9] = [
    ("16:9", 16.0 / 9.0),
    ("1:1", 1.0),
    ("21:9", 21.0 / 9.0),
    ("2:3", 2.0 / 3.0),
    ("3:2", 3.0 / 2.0),
    ("4:5", 4.0 / 5.0),
    ("5:4", 5.0 / 4.0),
    ("9:16", 9.0 / 16.0),
    ("9:21", 9.0 / 21.0),
];

/// The ratio of [`RATIOS`] closest to `width` by `height`, as SillyTavern's
/// `getClosestAspectRatio` picks one: the first of the list on a tie, and
/// `1:1` where a side is zero.
///
/// ```
/// use taverne::provider::chat::openrouter::images::aspect_ratio;
/// assert_eq!(aspect_ratio(512, 512), "1:1");
/// assert_eq!(aspect_ratio(1920, 1080), "16:9");
/// assert_eq!(aspect_ratio(512, 768), "2:3");
/// assert_eq!(aspect_ratio(768, 512), "3:2");
/// assert_eq!(aspect_ratio(0, 512), "1:1");
/// ```
#[must_use]
pub fn aspect_ratio(width: u32, height: u32) -> &'static str {
    if width == 0 || height == 0 {
        return "1:1";
    }
    let wanted = f64::from(width) / f64::from(height);
    let mut best = RATIOS[0];
    for found in RATIOS {
        if (wanted - found.1).abs() < (wanted - best.1).abs() {
            best = found;
        }
    }
    best.0
}

/// One model that answers with pictures: the id a request names it by, and the
/// name to show.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImageModel {
    pub id: String,
    pub name: String,
}

/// A picture a model drew, as bytes. The kind is read back from the bytes
/// where it is stored, so the data URL's own media type is not kept.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Drawn {
    pub bytes: Vec<u8>,
}

/// A client for OpenRouter's picture generation, which goes through chat
/// completions with `modalities: ["image"]`.
#[derive(Clone, Debug)]
pub struct Images {
    http: http::Client,
    base: String,
    key: Key,
}

impl Images {
    /// `base` is the API root, [`crate::provider::chat::openrouter::client::BASE`]
    /// for the real one or a test's own server.
    pub fn new(key: Key, base: impl Into<String>) -> Self {
        Self {
            http: http::Client::from_env(),
            base: base.into(),
            key,
        }
    }

    /// The same client, enforcing `policy` on outbound requests.
    #[must_use]
    pub fn with_policy(mut self, policy: http::Policy) -> Self {
        self.http = http::Client::with_policy(policy);
        self
    }

    /// A picture of `prompt` from `model`, at `ratio`, one of [`RATIOS`].
    ///
    /// The request is the one SillyTavern sends: one user message of the
    /// prompt, `modalities: ["image"]` and `image_config.aspect_ratio`. The
    /// picture comes back as the data URL of the first image of the first
    /// choice.
    /// <https://openrouter.ai/docs/features/multimodal/image-generation>
    pub async fn generate(
        &self,
        model: &str,
        prompt: &str,
        ratio: &str,
    ) -> Result<Drawn, ProviderError> {
        let body = json!({
            "model": model,
            "messages": [{"role": "user", "content": prompt}],
            "modalities": ["image"],
            "image_config": {"aspect_ratio": ratio},
        });
        let answered = self.ask(
            self.http.post(self.at("/chat/completions"))?.json(&body),
            model,
        );
        let parsed = answered.await?;
        let url = parsed["choices"][0]["message"]["images"][0]["image_url"]["url"]
            .as_str()
            .ok_or_else(|| ProviderError::Protocol {
                detail: "the answer carries no picture".to_owned(),
            })?;
        Ok(Drawn {
            bytes: decode(url)?,
        })
    }

    /// Every model that takes text and answers with pictures, by id.
    ///
    /// The list is asked for with `output_modalities=image` and filtered again
    /// on both modalities, as SillyTavern's `fetchModelsByModality` does,
    /// because the query is a hint the provider may widen.
    pub async fn models(&self) -> Result<Vec<ImageModel>, ProviderError> {
        let asked = self.at("/models?output_modalities=image");
        let parsed = self.ask(self.http.get(asked)?, "").await?;
        let listed = parsed["data"]
            .as_array()
            .ok_or_else(|| ProviderError::Protocol {
                detail: "the model list is no array".to_owned(),
            })?;
        let mut found: Vec<ImageModel> = listed.iter().filter_map(drawing).collect();
        found.sort_by(|one, other| one.id.cmp(&other.id));
        Ok(found)
    }

    fn at(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    /// Sends `request`, signed as the chat client signs one, and reads the
    /// answer as JSON. A failed status, or a body carrying `error`, becomes
    /// the provider's own error, with `model` named where one was asked for.
    async fn ask(
        &self,
        request: reqwest::RequestBuilder,
        model: &str,
    ) -> Result<Value, ProviderError> {
        let response = request
            .header("Authorization", self.key.bearer())
            .header("HTTP-Referer", REFERER)
            .header("X-Title", crate::NAME)
            .send()
            .await?;
        let status = response.status();
        let body = response.text().await?;
        if !status.is_success() {
            return Err(ProviderError::from_api(
                Some(status.as_u16()),
                &body,
                model,
                &self.key,
            ));
        }
        let parsed: Value =
            serde_json::from_str(&body).map_err(|error| ProviderError::Protocol {
                detail: error.to_string(),
            })?;
        if parsed.get("error").is_some() {
            return Err(ProviderError::from_api(None, &body, model, &self.key));
        }
        Ok(parsed)
    }
}

/// One listed model, when it takes text and answers with pictures. The name
/// falls back to the id, as SillyTavern's own mapping does.
fn drawing(entry: &Value) -> Option<ImageModel> {
    let has = |key: &str, wanted: &str| {
        entry["architecture"][key]
            .as_array()
            .is_some_and(|names| names.iter().any(|name| name.as_str() == Some(wanted)))
    };
    if !has("input_modalities", "text") || !has("output_modalities", "image") {
        return None;
    }
    let id = entry["id"].as_str().filter(|id| !id.is_empty())?;
    Some(ImageModel {
        id: id.to_owned(),
        name: entry["name"]
            .as_str()
            .filter(|name| !name.is_empty())
            .unwrap_or(id)
            .to_owned(),
    })
}

/// The bytes of a `data:<media type>;base64,<data>` URL, which is how
/// OpenRouter sends a picture back.
fn decode(url: &str) -> Result<Vec<u8>, ProviderError> {
    let wrong = |detail: &str| ProviderError::Protocol {
        detail: detail.to_owned(),
    };
    let rest = url
        .strip_prefix("data:")
        .ok_or_else(|| wrong("the picture is no data URL"))?;
    let (_, data) = rest
        .split_once(";base64,")
        .ok_or_else(|| wrong("the picture is no base64 data URL"))?;
    STANDARD
        .decode(data)
        .map_err(|error| wrong(&format!("the picture is not base64: {error}")))
}
