//! What `settings.json` holds for image generation under
//! `extension_settings.sd`, with the defaults of the `defaultSettings` object
//! in SillyTavern's `public/scripts/extensions/stable-diffusion/index.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/stable-diffusion/index.js>).
//!
//! Only the keys taverne's one backend reads are answered and changed. Every
//! other key of the file, the ones the backends out of scope use among them,
//! is left where it is.

use std::sync::LazyLock;

use serde_json::{Map, Value, json};

use crate::extensions::sd::mode::Mode;
use crate::extensions::sd::prompt::Prefixes;
use crate::store::settings::file::Settings as File;

/// Where the settings sit in `settings.json`.
pub const AT: [&str; 2] = ["extension_settings", "sd"];

const PREFIX: &str = "best quality, absurdres, aesthetic,";

const NEGATIVE: &str = "lowres, bad anatomy, bad hands, text, error, cropped, worst quality, low quality, normal quality, jpeg artifacts, signature, watermark, username, blurry";

/// The message a generated picture goes into, `prompts[-1]` of SillyTavern's
/// `generationMode.MESSAGE`.
pub const MESSAGE_TEMPLATE: &str = "[{{char}} sends a picture that contains: {{prompt}}].";

/// The key `prompts` holds the message template under.
pub const MESSAGE_KEY: &str = "-1";

/// Default prompt templates for each image-generation mode, using the standard
/// numeric mode keys expected in `extension_settings.sd.prompts`.
static TEMPLATES: LazyLock<Map<String, Value>> = LazyLock::new(|| {
    let mut held = Map::new();
    let mut put = |mode: Mode, text: &str| {
        held.insert(mode.number().to_string(), Value::from(text));
    };
    put(
        Mode::Character,
        "Describe {{char}}'s visible appearance as a single comma-separated list of short visual tags, starting with 'full body portrait,'. Cover name, species or race, gender, approximate age, outfit, role, and distinctive physical traits. Include only details visible in a still photograph and omit personality, dialogue, scents, or prose sentences.",
    );
    put(
        Mode::Face,
        "Describe {{char}}'s head and upper body as a single comma-separated list of short visual tags, starting with 'close up facial portrait,'. Cover name, species or race, gender, approximate age, facial features, expression, hairstyle or headwear, and upper-body attire. Stop at the shoulders, keep to details visible in a still photograph, and avoid full sentences.",
    );
    put(
        Mode::User,
        "Pause the story and output only a single comma-separated list of visual tags depicting {{user}}'s physical appearance, starting with 'full body portrait,'. Include name, species or race, gender, approximate age, clothing, occupation, and visible physical traits. Limit the output to still-image visuals without prose sentences, dialogue, or story continuation.",
    );
    put(
        Mode::Scenario,
        "Pause the story and summarize the current scene visually: briefly cover recent story context, {{char}}'s appearance, and the surrounding setting. Output only the visual description without speaking in character as {{char}}.",
    );
    put(Mode::Now, NOW);
    put(
        Mode::RawLast,
        "Pause the story and return the exact text of the most recent chat message verbatim, with no added commentary, framing, or continuation.",
    );
    put(
        Mode::Background,
        "Pause the story and output only a single comma-separated list of visual tags describing {{char}}'s environment, starting with 'background,'. Cover setting, time of day, weather, lighting, and notable scenery. Exclude characters, names, personality traits, and prose sentences, and do not continue the story.",
    );
    held.insert(MESSAGE_KEY.to_owned(), Value::from(MESSAGE_TEMPLATE));
    held
});

/// Default visual-tag extraction template for the latest message (`Mode::Now`).
const NOW: &str = "Pause the story and reply with a single comma-separated list of concise visual tags depicting the last chat message.

Refer to people using neutral nouns or pronouns (such as '1 man', '1 woman', 'he', 'she') rather than names, and omit invisible details like thoughts, emotions, or spoken lines.

Order the tags as follows:
1. Setting or location of the scene.
2. Count and type or gender of the visible figures (including both {{user}} and {{char}}).
3. Framing or relative camera angle (with 'POV' when appropriate).
4. Main visible action occurring in the latest message.
5. {{char}}'s visible appearance, expression, and pose or action.
6. {{user}}'s visible appearance and pose or action, noting any direct physical contact clearly.

Format the response on one line as comma-separated tags only.";

/// The keys taverne answers and changes, each at SillyTavern's default.
static DEFAULTS: LazyLock<Map<String, Value>> = LazyLock::new(|| {
    let defaults = json!({
        "model": "",
        "width": 512,
        "height": 512,
        "prompt_prefix": PREFIX,
        "negative_prompt": NEGATIVE,
        "minimal_prompt_processing": false,
        "snap": false,
        "interactive_mode": false,
        "wand_visible": false,
        "command_visible": false,
    });
    match defaults {
        Value::Object(map) => map,
        _ => Map::new(),
    }
});

/// The settings as the file holds them, each at its default where the file
/// holds none or holds one of the wrong type, plus `prompts` and the
/// per-character prefixes.
pub fn view(settings: &File) -> Map<String, Value> {
    let held = held(settings);
    let mut shown: Map<String, Value> = DEFAULTS
        .iter()
        .map(|(key, default)| {
            let found = held.get(key).filter(|value| fits(value, default));
            (
                key.clone(),
                found.cloned().unwrap_or_else(|| default.clone()),
            )
        })
        .collect();
    shown.insert("prompts".to_owned(), Value::Object(templates(&held)));
    for key in ["character_prompts", "character_negative_prompts"] {
        let found = held.get(key).and_then(Value::as_object).cloned();
        shown.insert(key.to_owned(), Value::Object(found.unwrap_or_default()));
    }
    shown
}

/// Whether `found` is the kind `default` is, so that a key of the wrong type
/// in the file reads as the default rather than breaking the answer.
fn fits(found: &Value, default: &Value) -> bool {
    match default {
        Value::Bool(_) => found.is_boolean(),
        Value::String(_) => found.is_string(),
        Value::Number(_) => found.is_number(),
        _ => false,
    }
}

/// `prompts`, every mode's template at SillyTavern's default where the file
/// holds none, and the file's own keys for the modes taverne does not
/// generate kept as they are.
fn templates(held: &Map<String, Value>) -> Map<String, Value> {
    let mut out = match held.get("prompts") {
        Some(Value::Object(found)) => found.clone(),
        _ => Map::new(),
    };
    for (key, default) in TEMPLATES.iter() {
        let holds = out.get(key).is_some_and(Value::is_string);
        if !holds {
            out.insert(key.clone(), default.clone());
        }
    }
    out
}

fn held(settings: &File) -> Map<String, Value> {
    settings
        .at(&AT)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// What one picture is drawn with, read from the settings.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Drawing {
    /// The OpenRouter model, empty when none is chosen.
    pub model: String,
    pub width: u32,
    pub height: u32,
    /// Whether the cleanup keeps everything but the whitespace.
    pub minimal: bool,
}

impl Drawing {
    /// The settings as one picture needs them.
    #[must_use]
    pub fn read(settings: &File) -> Self {
        let shown = view(settings);
        let number = |key: &str| {
            shown
                .get(key)
                .and_then(Value::as_u64)
                .and_then(|found| u32::try_from(found).ok())
                .unwrap_or_default()
        };
        Self {
            model: shown
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            width: number("width"),
            height: number("height"),
            minimal: shown
                .get("minimal_prompt_processing")
                .and_then(Value::as_bool)
                .unwrap_or_default(),
        }
    }
}

/// The template `mode` asks the model with, and the message template under
/// [`MESSAGE_KEY`].
#[must_use]
pub fn template(settings: &File, key: &str) -> String {
    view(settings)
        .get("prompts")
        .and_then(Value::as_object)
        .and_then(|prompts| prompts.get(key))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// The prefixes `mode` draws `card` with: the shared ones always, the
/// character's own unless the mode leaves them off.
#[must_use]
pub fn prefixes(settings: &File, mode: Mode, card: &str) -> Prefixes {
    let shown = view(settings);
    let text = |key: &str| {
        shown
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let per_character = |key: &str| {
        shown
            .get(key)
            .and_then(Value::as_object)
            .and_then(|held| held.get(card))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let own = !mode.skips_character_prefix();
    Prefixes {
        prompt: text("prompt_prefix"),
        negative: text("negative_prompt"),
        character: if own {
            per_character("character_prompts")
        } else {
            String::new()
        },
        character_negative: if own {
            per_character("character_negative_prompts")
        } else {
            String::new()
        },
    }
}
