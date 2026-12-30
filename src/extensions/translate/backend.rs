//! The services a translation is asked of, as SillyTavern's
//! `src/endpoints/translate.js` asks them
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/translate.js>).

use serde_json::{Value, json};

use crate::extensions::translate::settings::{Provider, Settings};
use crate::provider::http;
use crate::provider::key::Key;
use crate::store::settings::secrets::Secrets;

/// The keyless endpoint `google-translate-api-x` calls, which needs no key and
/// no account.
pub const GOOGLE: &str = "https://translate.googleapis.com";

/// DeepL's free API, `deepl_endpoint` left at `free`.
pub const DEEPL_FREE: &str = "https://api-free.deepl.com/v2/translate";

/// DeepL's paid API, `deepl_endpoint` set to `pro`.
pub const DEEPL_PRO: &str = "https://api.deepl.com/v2/translate";

/// The name SillyTavern's `SECRET_KEYS` keeps the DeepL key under.
pub const DEEPL_KEY: &str = "deepl";

/// The name SillyTavern's `SECRET_KEYS` keeps the LibreTranslate key under.
pub const LIBRE_KEY: &str = "libre";

/// The name SillyTavern's `SECRET_KEYS` keeps the LibreTranslate server's URL
/// under.
pub const LIBRE_URL: &str = "libre_url";

/// How long a piece sent to Google may be, the size SillyTavern's
/// `chunkedTranslate` cuts a text into for it.
const GOOGLE_PIECE: usize = 5000;

/// Why a translation did not happen.
#[derive(Debug, thiserror::Error)]
pub enum TranslateError {
    /// A provider taverne has no backend for: Lingva, DeepLX, Bing, Yandex or
    /// OneRing.
    #[error("taverne does not translate with {0:?} yet")]
    NoProvider(String),
    /// The backend is named but cannot be reached until something is set.
    #[error("{0}")]
    Unconfigured(&'static str),
    /// The service answered, and turned the request down.
    #[error("{service} answered {status}: {body}")]
    Refused {
        service: &'static str,
        status: u16,
        body: String,
    },
    /// The service could not be reached at all.
    #[error("{service} could not be reached: {reason}")]
    Unreachable {
        service: &'static str,
        reason: String,
    },
    /// The service answered something that holds no translation.
    #[error("{service} answered no translation")]
    Unreadable { service: &'static str },
}

/// The service a translation is asked of, and what it is reached with. The
/// address is a field rather than a constant, so a test points a backend at a
/// server of its own without the real address becoming a setting.
#[derive(Clone, Debug)]
pub enum Backend {
    /// Google's keyless endpoint, at the root of [`GOOGLE`].
    Google { base: String },
    /// A LibreTranslate server, at the whole URL its `/translate` lies at,
    /// with the key it asks for if it asks for one.
    Libre { url: String, key: Option<Key> },
    /// DeepL, at [`DEEPL_FREE`] or [`DEEPL_PRO`].
    DeepL { base: String, key: Key },
}

impl Backend {
    /// Google's keyless endpoint, which every user has without setting
    /// anything up.
    pub fn google() -> Self {
        Self::Google {
            base: GOOGLE.to_owned(),
        }
    }

    /// The backend `settings` names, reached with what `secrets` holds for it.
    /// Fails when the provider needs a key or a URL that is not there yet, so
    /// a route can say which.
    pub fn of(settings: &Settings, secrets: &Secrets) -> Result<Self, TranslateError> {
        match &settings.provider {
            Provider::Google => Ok(Self::google()),
            Provider::Libre => {
                let url = secrets.active(LIBRE_URL).unwrap_or_default().trim();
                if url.is_empty() {
                    return Err(TranslateError::Unconfigured(
                        "set the LibreTranslate URL before translating with it",
                    ));
                }
                Ok(Self::Libre {
                    url: url.to_owned(),
                    key: secrets.active(LIBRE_KEY).map(Key::new),
                })
            }
            Provider::DeepL => {
                let key = secrets
                    .active(DEEPL_KEY)
                    .ok_or(TranslateError::Unconfigured(
                        "set the DeepL key before translating with it",
                    ))?;
                Ok(Self::DeepL {
                    base: if settings.deepl_pro {
                        DEEPL_PRO
                    } else {
                        DEEPL_FREE
                    }
                    .to_owned(),
                    key: Key::new(key),
                })
            }
            Provider::Other(name) => Err(TranslateError::NoProvider(name.clone())),
        }
    }

    fn service(&self) -> &'static str {
        match self {
            Self::Google { .. } => "Google Translate",
            Self::Libre { .. } => "LibreTranslate",
            Self::DeepL { .. } => "DeepL",
        }
    }

    fn key(&self) -> Option<&Key> {
        match self {
            Self::Google { .. } => None,
            Self::Libre { key, .. } => key.as_ref(),
            Self::DeepL { key, .. } => Some(key),
        }
    }
}

/// Translating with one backend.
pub struct Translator {
    http: http::Client,
    backend: Backend,
}

impl Translator {
    /// Builds a translator enforcing [`http::Policy::from_env`].
    pub fn new(backend: Backend) -> Self {
        Self {
            http: http::Client::from_env(),
            backend,
        }
    }

    /// The same translator, enforcing `policy` on outbound requests.
    #[must_use]
    pub fn with_policy(mut self, policy: http::Policy) -> Self {
        self.http = http::Client::with_policy(policy);
        self
    }

    /// The translation of `text` into the language `to` names, from `from` or
    /// from whatever the service makes of the text. Text that is empty or all
    /// spaces answers itself and no request is sent, as SillyTavern's
    /// `translate` answers it.
    pub async fn translate(
        &self,
        text: &str,
        to: &str,
        from: Option<&str>,
    ) -> Result<String, TranslateError> {
        if text.trim().is_empty() {
            return Ok(text.to_owned());
        }
        match &self.backend {
            Backend::Google { base } => {
                let mut whole = String::new();
                for piece in pieces(text, GOOGLE_PIECE) {
                    whole.push_str(&self.google(base, piece, to, from).await?);
                }
                Ok(whole)
            }
            Backend::Libre { url, key } => self.libre(url, key.as_ref(), text, to, from).await,
            Backend::DeepL { base, key } => self.deepl(base, key, text, to, from).await,
        }
    }

    async fn google(
        &self,
        base: &str,
        text: &str,
        to: &str,
        from: Option<&str>,
    ) -> Result<String, TranslateError> {
        let body = urlencoded(&[
            ("client", "gtx"),
            ("sl", from.map_or("auto", google_code)),
            ("tl", google_code(to)),
            ("dt", "t"),
            ("q", text),
        ]);
        let request = self
            .post(&format!("{base}/translate_a/single"))?
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(body);
        let answer = self.sent(request).await?;
        google_text(&answer).ok_or(TranslateError::Unreadable {
            service: self.backend.service(),
        })
    }

    async fn libre(
        &self,
        url: &str,
        key: Option<&Key>,
        text: &str,
        to: &str,
        from: Option<&str>,
    ) -> Result<String, TranslateError> {
        let request = self.post(url)?.json(&json!({
            "q": text,
            "source": from.map_or("auto", libre_code),
            "target": libre_code(to),
            "format": "text",
            "api_key": key.map_or("", Key::secret),
        }));
        let answer = self.sent(request).await?;
        answer["translatedText"]
            .as_str()
            .map(str::to_owned)
            .ok_or(TranslateError::Unreadable {
                service: self.backend.service(),
            })
    }

    async fn deepl(
        &self,
        base: &str,
        key: &Key,
        text: &str,
        to: &str,
        from: Option<&str>,
    ) -> Result<String, TranslateError> {
        let mut sent = json!({ "text": [text], "target_lang": deepl_code(to) });
        if let Some(from) = from {
            sent["source_lang"] = Value::from(deepl_code(from));
        }
        let request = self
            .post(base)?
            .header("Authorization", format!("DeepL-Auth-Key {}", key.secret()))
            .json(&sent);
        let answer = self.sent(request).await?;
        answer["translations"][0]["text"]
            .as_str()
            .map(str::to_owned)
            .ok_or(TranslateError::Unreadable {
                service: self.backend.service(),
            })
    }

    fn post(&self, url: &str) -> Result<reqwest::RequestBuilder, TranslateError> {
        let service = self.backend.service();
        self.http
            .post(url)
            .map_err(|blocked| TranslateError::Unreachable {
                service,
                reason: match self.backend.key() {
                    Some(key) => key.redact(&blocked.to_string()),
                    None => blocked.to_string(),
                },
            })
    }

    /// Sends `request` and reads the JSON it answers. A key never reaches the
    /// error, which may quote the request the service was sent.
    async fn sent(&self, request: reqwest::RequestBuilder) -> Result<Value, TranslateError> {
        let service = self.backend.service();
        let hide = |text: String| match self.backend.key() {
            Some(key) => key.redact(&text),
            None => text,
        };
        let answer = request
            .send()
            .await
            .map_err(|failure| TranslateError::Unreachable {
                service,
                reason: hide(failure.to_string()),
            })?;
        let status = answer.status();
        let body = answer
            .text()
            .await
            .map_err(|failure| TranslateError::Unreachable {
                service,
                reason: hide(failure.to_string()),
            })?;
        if !status.is_success() {
            return Err(TranslateError::Refused {
                service,
                status: status.as_u16(),
                body: hide(body).chars().take(400).collect(),
            });
        }
        serde_json::from_str(&body).map_err(|_| TranslateError::Unreadable { service })
    }
}

/// The translation out of what `translate_a/single` answers: the pieces it cut
/// the text into, each `[translated, original, ...]`, joined back together.
fn google_text(answer: &Value) -> Option<String> {
    let pieces = answer.get(0)?.as_array()?;
    let mut text = String::new();
    let mut found = false;
    for piece in pieces {
        if let Some(part) = piece.get(0).and_then(Value::as_str) {
            text.push_str(part);
            found = true;
        }
    }
    found.then_some(text)
}

/// `text` cut into pieces of at most `limit` characters, each cut at the last
/// line break or space that fits so that a word is not split in two.
fn pieces(text: &str, limit: usize) -> Vec<&str> {
    let mut rest = text;
    let mut all = Vec::new();
    while !rest.is_empty() {
        if rest.chars().count() <= limit {
            all.push(rest);
            break;
        }
        let end = rest
            .char_indices()
            .nth(limit)
            .map_or(rest.len(), |(at, _)| at);
        let cut = rest[..end]
            .rfind('\n')
            .or_else(|| rest[..end].rfind(' '))
            .map_or(end, |at| at + 1);
        let (piece, tail) = rest.split_at(cut);
        all.push(piece);
        rest = tail;
    }
    all
}

/// `fields` as an `application/x-www-form-urlencoded` body, which is how
/// `google-translate-api-x` sends the text
/// (<https://url.spec.whatwg.org/#urlencoded-serializing>).
fn urlencoded(fields: &[(&str, &str)]) -> String {
    let mut body = String::new();
    for (name, value) in fields {
        if !body.is_empty() {
            body.push('&');
        }
        body.push_str(name);
        body.push('=');
        for byte in value.bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                    body.push(char::from(byte));
                }
                b' ' => body.push('+'),
                _ => body.push_str(&format!("%{byte:02X}")),
            }
        }
    }
    body
}

/// Google takes the language codes of SillyTavern's list as they are, but not
/// `pt-BR`.
fn google_code(code: &str) -> &str {
    if code == "pt-BR" { "pt" } else { code }
}

/// LibreTranslate names Traditional Chinese `zt`, and has one Portuguese.
fn libre_code(code: &str) -> &str {
    match code {
        "zh-CN" => "zh",
        "zh-TW" => "zt",
        "pt-BR" | "pt-PT" => "pt",
        other => other,
    }
}

/// DeepL names its languages in capitals and has one Chinese
/// (<https://developers.deepl.com/docs/api-reference/translate>).
fn deepl_code(code: &str) -> String {
    match code {
        "zh-CN" | "zh-TW" => "ZH".to_owned(),
        other => other.to_uppercase(),
    }
}
