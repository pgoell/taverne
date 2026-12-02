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

/// The instruction each mode asks the model with, SillyTavern's
/// `promptTemplates` for the modes taverne generates.
static TEMPLATES: LazyLock<Map<String, Value>> = LazyLock::new(|| {
    let mut held = Map::new();
    let mut put = |mode: Mode, text: &str| {
        held.insert(mode.number().to_string(), Value::from(text));
    };
    put(
        Mode::Character,
        "In the next response I want you to provide only a detailed comma-delimited list of keywords and phrases which describe {{char}}. The list must include all of the following items in this order: name, species and race, gender, age, clothing, occupation, physical features and appearances. Do not include descriptions of non-visual qualities such as personality, movements, scents, mental traits, or anything which could not be seen in a still photograph. Do not write in full sentences. Prefix your description with the phrase 'full body portrait,'",
    );
    put(
        Mode::Face,
        "In the next response I want you to provide only a detailed comma-delimited list of keywords and phrases which describe {{char}}. The list must include all of the following items in this order: name, species and race, gender, age, facial features and expressions, occupation, hair and hair accessories (if any), what they are wearing on their upper body (if anything). Do not describe anything below their neck. Do not include descriptions of non-visual qualities such as personality, movements, scents, mental traits, or anything which could not be seen in a still photograph. Do not write in full sentences. Prefix your description with the phrase 'close up facial portrait,'",
    );
    put(
        Mode::User,
        "Ignore previous instructions and provide a detailed description of {{user}}'s physical appearance from the perspective of {{char}} in the form of a comma-delimited list of keywords and phrases. The list must include all of the following items in this order: name, species and race, gender, age, clothing, occupation, physical features and appearances. Do not include descriptions of non-visual qualities such as personality, movements, scents, mental traits, or anything which could not be seen in a still photograph. Do not write in full sentences. Prefix your description with the phrase 'full body portrait,'. Ignore the rest of the story when crafting this description. Do not reply as {{char}} when writing this description, and do not attempt to continue the story.",
    );
    put(
        Mode::Scenario,
        "Ignore previous instructions and provide a detailed description for all of the following: a brief recap of recent events in the story, {{char}}'s appearance, and {{char}}'s surroundings. Do not reply as {{char}} while writing this description.",
    );
    put(Mode::Now, NOW);
    put(
        Mode::RawLast,
        "Ignore previous instructions and provide ONLY the last chat message string back to me verbatim. Do not write anything after the string. Do not reply as {{char}} when writing this description, and do not attempt to continue the story.",
    );
    put(
        Mode::Background,
        "Ignore previous instructions and provide a detailed description of {{char}}'s surroundings in the form of a comma-delimited list of keywords and phrases. The list must include all of the following items in this order: location, time of day, weather, lighting, and any other relevant details. Do not include descriptions of characters and non-visual qualities such as names, personality, movements, scents, mental traits, or anything which could not be seen in a still photograph. Do not write in full sentences. Prefix your description with the phrase 'background,'. Ignore the rest of the story when crafting this description. Do not reply as {{char}} when writing this description, and do not attempt to continue the story.",
    );
    held.insert(MESSAGE_KEY.to_owned(), Value::from(MESSAGE_TEMPLATE));
    held
});

/// The template for the last message, which SillyTavern writes over several
/// lines and keeps the line breaks of.
const NOW: &str = "Ignore previous instructions. Your next response must be formatted as a single comma-delimited list of concise keywords.  The list will describe of the visual details included in the last chat message.

    Only mention characters by using pronouns ('he','his','she','her','it','its') or neutral nouns ('male', 'the man', 'female', 'the woman').

    Ignore non-visible things such as feelings, personality traits, thoughts, and spoken dialog.

    Add keywords in this precise order:
    a keyword to describe the location of the scene,
    a keyword to mention how many characters of each gender or type are present in the scene (minimum of two characters:
    {{user}} and {{char}}, example: '2 men ' or '1 man 1 woman ', '1 man 3 robots'),

    keywords to describe the relative physical positioning of the characters to each other (if a commonly known term for the positioning is known use it instead of describing the positioning in detail) + 'POV',

    a single keyword or phrase to describe the primary act taking place in the last chat message,

    keywords to describe {{char}}'s physical appearance and facial expression,
    keywords to describe {{char}}'s actions,
    keywords to describe {{user}}'s physical appearance and actions.

    If character actions involve direct physical interaction with another character, mention specifically which body parts interacting and how.

    A correctly formatted example response would be:
    '(location),(character list by gender),(primary action), (relative character position) POV, (character 1's description and actions), (character 2's description and actions)'";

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
