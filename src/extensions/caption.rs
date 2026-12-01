//! What `settings.json` holds for captioning under
//! `extension_settings.caption`, with the defaults of
//! SillyTavern's `public/scripts/extensions/caption/index.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/caption/index.js>),
//! and the message a caption goes into.

use std::sync::LazyLock;

use serde_json::{Map, Value, json};

use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::engine::evaluate;
use crate::store::settings::file::Settings as File;

/// `PROMPT_DEFAULT`: what the model is asked about a picture.
pub const PROMPT: &str = "What's in this image?";

/// `TEMPLATE_DEFAULT`: the message the caption goes into.
pub const TEMPLATE: &str = "[{{user}} sends {{char}} a picture that contains: {{caption}}]";

/// Where the caption goes in the template. SillyTavern passes it to
/// `substituteParams` as a dynamic macro, which matches it whatever its case.
const CAPTION: &str = "{{caption}}";

/// The source taverne captions with. SillyTavern's `local` and `extras` run a
/// model inside its own server or beside it, and `horde` is a service of its
/// own, so taverne offers this one alone.
const SOURCE: &str = "multimodal";

/// Every key taverne reads from `extension_settings.caption`, at the value
/// SillyTavern's `migrateSettings` leaves it at. `multimodal_model` starts
/// empty rather than at SillyTavern's OpenAI default, because the name of a
/// model on one service names none on OpenRouter.
static DEFAULTS: LazyLock<Map<String, Value>> = LazyLock::new(|| {
    let defaults = json!({
        "source": SOURCE,
        "multimodal_api": "openrouter",
        "multimodal_model": "",
        "prompt": PROMPT,
        "template": TEMPLATE,
        "auto_mode": false,
        "refine_mode": false,
        "prompt_ask": false,
        "show_in_chat": false,
    });
    match defaults {
        Value::Object(map) => map,
        _ => Map::new(),
    }
});

/// What the server reads to caption a picture.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Settings {
    /// `multimodal_model`: the OpenRouter model that looks at the picture.
    /// Empty until the user picks one.
    pub model: String,
    /// `prompt`: what the model is asked, with its macros still to resolve.
    pub prompt: String,
    /// `template`: the message the caption goes into.
    pub template: String,
}

impl Settings {
    /// The captioning settings `settings` holds, each one it leaves out at
    /// SillyTavern's default.
    pub fn read(settings: &File) -> Self {
        let text = |key: &str| match held(settings).get(key).and_then(Value::as_str) {
            Some(found) if !found.trim().is_empty() => found.to_owned(),
            _ => DEFAULTS[key].as_str().unwrap_or_default().to_owned(),
        };
        Self {
            model: held(settings)
                .get("multimodal_model")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_owned(),
            prompt: text("prompt"),
            template: text("template"),
        }
    }
}

/// The message a caption goes into: `template` with its macros resolved and
/// `caption` in place of every `{{caption}}`.
///
/// A template that names no caption gets one appended, as
/// `wrapCaptionTemplate` does, so that the caption is never dropped. The
/// caption goes in after the macros run, so a picture the model describes with
/// braces in it is never read as a macro.
///
/// ```
/// use taverne::extensions::caption::{TEMPLATE, message};
/// use taverne::prompt::macros::context::Context;
/// use taverne::prompt::macros::context::variables::Variables;
///
/// let context = Context {
///     user: "Ada".to_owned(),
///     char: "Bea".to_owned(),
///     ..Context::default()
/// };
/// assert_eq!(
///     message(TEMPLATE, "a red door", &context, &mut Variables::default()),
///     "[Ada sends Bea a picture that contains: a red door]",
/// );
/// assert_eq!(
///     message("{{user}} sent:", "{{char}}", &context, &mut Variables::default()),
///     "Ada sent: {{char}}",
/// );
/// ```
pub fn message(
    template: &str,
    caption: &str,
    context: &Context,
    variables: &mut Variables,
) -> String {
    let named = if find(template).is_some() {
        template.to_owned()
    } else {
        format!("{template} {CAPTION}")
    };
    let mut out = String::new();
    let resolved = evaluate(&named, context, variables);
    let mut rest = resolved.as_str();
    while let Some(at) = find(rest) {
        out.push_str(&rest[..at]);
        out.push_str(caption);
        rest = &rest[at + CAPTION.len()..];
    }
    out.push_str(rest);
    out
}

/// Every key taverne reads, as `settings` holds it or at its default, each of
/// the type its default has.
pub fn view(settings: &File) -> Map<String, Value> {
    let held = held(settings);
    DEFAULTS
        .iter()
        .map(|(key, default)| {
            let found = held.get(key).filter(|value| match default {
                Value::Bool(_) => value.is_boolean(),
                _ => value.is_string(),
            });
            (
                key.clone(),
                found.cloned().unwrap_or_else(|| default.clone()),
            )
        })
        .collect()
}

/// Where `{{caption}}` starts in `text`, whatever its case. A match of ASCII
/// bytes starts no character of its own, so the index is a char boundary.
fn find(text: &str) -> Option<usize> {
    text.as_bytes()
        .windows(CAPTION.len())
        .position(|window| window.eq_ignore_ascii_case(CAPTION.as_bytes()))
}

/// Where `settings.json` keeps the captioning settings.
pub const AT: [&str; 2] = ["extension_settings", "caption"];

fn held(settings: &File) -> &Map<String, Value> {
    static EMPTY: LazyLock<Map<String, Value>> = LazyLock::new(Map::new);
    settings
        .at(&AT)
        .and_then(Value::as_object)
        .unwrap_or(&EMPTY)
}
