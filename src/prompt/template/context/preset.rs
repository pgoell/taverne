use serde::Serialize;
use serde_json::ser::{PrettyFormatter, Serializer};
use serde_json::{Map, Value};

/// A context preset as it sits in a file: the [`Settings`] taverne reads, and
/// every key the file holds so that [`Preset::to_json`] writes it back
/// unchanged.
///
/// Nothing sets a setting, so the two can never disagree.
///
/// ```
/// use taverne::prompt::template::context::preset::Preset;
///
/// let text = "{\n    \"name\": \"Mine\",\n    \"story_string\": \"{{description}}\",\n    \"mine\": 7\n}\n";
/// let preset = Preset::parse(text).unwrap();
/// assert_eq!(preset.settings().name, "Mine");
/// assert_eq!(preset.to_json(), text);
/// ```
#[derive(Clone, Debug)]
pub struct Preset {
    settings: Settings,
    fields: Map<String, Value>,
}

/// What a context preset says. Every field is a key SillyTavern's context
/// preset carries, and a key the file leaves out reads as the value
/// SillyTavern falls back to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Settings {
    /// `name`: what the preset is called in the dropdown.
    pub name: String,
    /// `story_string`: the template this module renders.
    pub story_string: String,
    /// `example_separator`: what goes between two blocks of dialogue
    /// examples.
    pub example_separator: String,
    /// `chat_start`: what goes between the examples and the chat.
    pub chat_start: String,
    /// `use_stop_strings`: whether [`Settings::chat_start`] and
    /// [`Settings::example_separator`] also stop the model.
    pub use_stop_strings: bool,
    /// `names_as_stop_strings`: whether a message prefix of `<name>:` stops
    /// the model.
    pub names_as_stop_strings: bool,
    /// `story_string_position`: where the rendered story string goes.
    pub position: Position,
    /// `story_string_depth`: how many messages from the end the story string
    /// goes, for [`Position::InChat`].
    pub depth: u32,
    /// `story_string_role`: which role the story string speaks as, for
    /// [`Position::InChat`].
    pub role: Role,
    /// `always_force_name2`: whether the character's name is appended to the
    /// prompt so the model answers as them.
    pub always_force_name2: bool,
    /// `trim_sentences`: whether an answer is cut back to its last whole
    /// sentence.
    pub trim_sentences: bool,
    /// `single_line`: whether an answer is cut back to its first line.
    pub single_line: bool,
}

/// Where the story string goes, from `extension_prompt_types` in
/// SillyTavern's `public/script.js`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Position {
    /// `NONE` (-1): nowhere.
    Nowhere,
    /// `IN_PROMPT` (0): at the top of the context, which SillyTavern falls
    /// back to.
    InPrompt,
    /// `IN_CHAT` (1): among the chat messages, at [`Settings::depth`].
    InChat,
    /// `BEFORE_PROMPT` (2): ahead of the prompt.
    BeforePrompt,
}

/// Which role an in-chat story string speaks as, from
/// `extension_prompt_roles` in SillyTavern's `public/script.js`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    /// `SYSTEM` (0), which SillyTavern falls back to.
    System,
    /// `USER` (1).
    User,
    /// `ASSISTANT` (2).
    Assistant,
}

/// Why a file is no context preset.
#[derive(Debug, thiserror::Error)]
pub enum PresetError {
    /// The text is not JSON.
    #[error("the context preset is not JSON: {0}")]
    Json(#[from] serde_json::Error),
    /// The JSON is not an object.
    #[error("the context preset is not a JSON object")]
    NotAnObject,
    /// A key holds something else than the setting it names.
    #[error("the context preset's {key} is not {wanted}")]
    Field {
        /// The key.
        key: &'static str,
        /// What the key takes.
        wanted: &'static str,
    },
    /// `story_string_position` is no `extension_prompt_types` value.
    #[error("{0} is no story string position: SillyTavern has -1, 0, 1 and 2")]
    Position(i64),
    /// `story_string_role` is no `extension_prompt_roles` value.
    #[error("{0} is no story string role: SillyTavern has 0, 1 and 2")]
    Role(i64),
}

impl Preset {
    /// Reads a preset from the JSON text of a file.
    pub fn parse(text: &str) -> Result<Self, PresetError> {
        let Value::Object(fields) = serde_json::from_str(text)? else {
            return Err(PresetError::NotAnObject);
        };
        Ok(Self {
            settings: Settings::read(&fields)?,
            fields,
        })
    }

    /// What the preset says.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The preset as SillyTavern writes it: every key the file held, in the
    /// order it held them, indented with four spaces and ending in a newline,
    /// which is `JSON.stringify(preset, null, 4)` and the newline its
    /// `writeFileSync` call adds.
    pub fn to_json(&self) -> String {
        let mut out = Vec::new();
        let mut serializer =
            Serializer::with_formatter(&mut out, PrettyFormatter::with_indent(b"    "));
        self.fields
            .serialize(&mut serializer)
            .expect("writing JSON into a Vec cannot fail");
        let mut text = String::from_utf8(out).expect("serde_json writes UTF-8");
        text.push('\n');
        text
    }
}

impl Settings {
    fn read(fields: &Map<String, Value>) -> Result<Self, PresetError> {
        Ok(Self {
            name: text(fields, "name")?,
            story_string: text(fields, "story_string")?,
            example_separator: text(fields, "example_separator")?,
            chat_start: text(fields, "chat_start")?,
            use_stop_strings: flag(fields, "use_stop_strings")?,
            names_as_stop_strings: flag(fields, "names_as_stop_strings")?,
            position: Position::read(whole(fields, "story_string_position")?)?,
            depth: depth(fields)?,
            role: Role::read(whole(fields, "story_string_role")?)?,
            always_force_name2: flag(fields, "always_force_name2")?,
            trim_sentences: flag(fields, "trim_sentences")?,
            single_line: flag(fields, "single_line")?,
        })
    }
}

impl Position {
    fn read(value: Option<i64>) -> Result<Self, PresetError> {
        match value {
            None | Some(0) => Ok(Self::InPrompt),
            Some(-1) => Ok(Self::Nowhere),
            Some(1) => Ok(Self::InChat),
            Some(2) => Ok(Self::BeforePrompt),
            Some(found) => Err(PresetError::Position(found)),
        }
    }
}

impl Role {
    fn read(value: Option<i64>) -> Result<Self, PresetError> {
        match value {
            None | Some(0) => Ok(Self::System),
            Some(1) => Ok(Self::User),
            Some(2) => Ok(Self::Assistant),
            Some(found) => Err(PresetError::Role(found)),
        }
    }
}

fn text(fields: &Map<String, Value>, key: &'static str) -> Result<String, PresetError> {
    match fields.get(key) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(found)) => Ok(found.clone()),
        Some(_) => Err(PresetError::Field {
            key,
            wanted: "a string",
        }),
    }
}

fn flag(fields: &Map<String, Value>, key: &'static str) -> Result<bool, PresetError> {
    match fields.get(key) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(found)) => Ok(*found),
        Some(_) => Err(PresetError::Field {
            key,
            wanted: "true or false",
        }),
    }
}

fn whole(fields: &Map<String, Value>, key: &'static str) -> Result<Option<i64>, PresetError> {
    match fields.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(found)) => found.as_i64().map(Some).ok_or(PresetError::Field {
            key,
            wanted: "a whole number",
        }),
        Some(_) => Err(PresetError::Field {
            key,
            wanted: "a whole number",
        }),
    }
}

const DEPTH: &str = "story_string_depth";

fn depth(fields: &Map<String, Value>) -> Result<u32, PresetError> {
    let Some(found) = whole(fields, DEPTH)? else {
        return Ok(1);
    };
    u32::try_from(found).map_err(|_| PresetError::Field {
        key: DEPTH,
        wanted: "a whole number of zero or more",
    })
}
