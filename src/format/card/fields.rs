use serde_json::{Map, Value};

const DEFAULT_TALKATIVENESS: f64 = 0.5;
const DEFAULT_DEPTH: i64 = 4;
const DEFAULT_ROLE: &str = "system";

const DATA_KEYS: [&str; 16] = [
    "name",
    "nickname",
    "description",
    "personality",
    "scenario",
    "first_mes",
    "mes_example",
    "creator_notes",
    "system_prompt",
    "post_history_instructions",
    "alternate_greetings",
    "tags",
    "creator",
    "character_version",
    "character_book",
    "extensions",
];

const TOP_LEVEL_ONLY_KEYS: [&str; 5] = ["spec", "spec_version", "data", "talkativeness", "fav"];

const EXTENSION_KEYS: [&str; 4] = ["talkativeness", "fav", "world", "depth_prompt"];

const DEPTH_PROMPT_KEYS: [&str; 3] = ["prompt", "depth", "role"];

const TEXT_FIELDS: [&str; 11] = [
    "name",
    "description",
    "personality",
    "scenario",
    "first_mes",
    "mes_example",
    "creator_notes",
    "system_prompt",
    "post_history_instructions",
    "creator",
    "character_version",
];

const LIST_FIELDS: [&str; 2] = ["alternate_greetings", "tags"];

/// A character card. A V1, V2 or V3 file reads into this one shape, and every
/// key taverne does not know is kept, so a write puts it back where it was.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub name: String,
    /// V3's `nickname`. `None` keeps the key out of the written card.
    /// [`Self::chat_name`] is the name to show.
    pub nickname: Option<String>,
    pub description: String,
    pub personality: String,
    pub scenario: String,
    pub first_mes: String,
    pub mes_example: String,
    pub creator_notes: String,
    pub system_prompt: String,
    pub post_history_instructions: String,
    pub alternate_greetings: Vec<String>,
    pub tags: Vec<String>,
    pub creator: String,
    pub character_version: String,
    /// The embedded lorebook, as it was stored. Typing it is issue #23.
    pub character_book: Option<Value>,
    pub extensions: Extensions,
    /// The top-level keys taverne does not know, such as `avatar`, `chat` and
    /// `create_date`.
    pub unknown: Map<String, Value>,
    /// The keys in `data` taverne does not know, such as V3's
    /// `group_only_greetings`.
    pub unknown_data: Map<String, Value>,
}

/// The `extensions` object, with the fields SillyTavern keeps there.
#[derive(Clone, Debug, PartialEq)]
pub struct Extensions {
    pub talkativeness: f64,
    pub fav: bool,
    pub world: String,
    pub depth_prompt: DepthPrompt,
    /// The keys in `extensions` taverne does not know, one per extension that
    /// stores its own settings on the card.
    pub unknown: Map<String, Value>,
}

/// A note SillyTavern injects `depth` messages from the end of the chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DepthPrompt {
    pub prompt: String,
    pub depth: i64,
    pub role: String,
    /// Keys inside `depth_prompt` taverne does not know.
    pub unknown: Map<String, Value>,
}

impl Card {
    /// Reads a V1, V2 or V3 card. A field in `data` wins over its top-level
    /// copy, as SillyTavern's `readFromV2` does; a missing or ill-typed field
    /// falls back to the top level and then to SillyTavern's default.
    pub fn from_value(raw: &Value) -> Self {
        let empty = Map::new();
        let top = raw.as_object().unwrap_or(&empty);
        let data = top.get("data").and_then(Value::as_object);
        let source = Source { data, top };
        Self {
            name: source.text("name"),
            nickname: source.opt_text("nickname"),
            description: source.text("description"),
            personality: source.text("personality"),
            scenario: source.text("scenario"),
            first_mes: source.text("first_mes"),
            mes_example: source.text("mes_example"),
            creator_notes: source.text("creator_notes"),
            system_prompt: source.text("system_prompt"),
            post_history_instructions: source.text("post_history_instructions"),
            alternate_greetings: source.list("alternate_greetings"),
            tags: source.list("tags"),
            creator: source.text("creator"),
            character_version: source.text("character_version"),
            character_book: source.get("character_book").cloned(),
            extensions: Extensions::read(&source),
            unknown: unknown_keys(top, |key| {
                DATA_KEYS.contains(&key) || TOP_LEVEL_ONLY_KEYS.contains(&key)
            }),
            unknown_data: data
                .map(|fields| unknown_keys(fields, |key| DATA_KEYS.contains(&key)))
                .unwrap_or_default(),
        }
    }

    /// The name the character goes by in a chat, which `{{char}}` becomes: the
    /// nickname, or the card's name when the nickname is missing or blank
    /// (<https://github.com/kwaroran/character-card-spec-v3/blob/main/SPEC_V3.md>).
    #[must_use]
    pub fn chat_name(&self) -> &str {
        self.nickname
            .as_deref()
            .map(str::trim)
            .filter(|nickname| !nickname.is_empty())
            .unwrap_or(&self.name)
    }

    /// The card as SillyTavern's `charaFormatData` writes it: the V1 copies and
    /// `spec` `chara_card_v2` at the top level, the V2 fields in `data`, the
    /// four known extensions over the ones the card carried, and every kept key
    /// back in its place.
    pub fn to_value(&self) -> Value {
        Value::Object(self.to_fields())
    }

    pub(super) fn to_fields(&self) -> Map<String, Value> {
        let mut top = self.unknown.clone();
        top.extend(owned([
            ("name", self.name.clone().into()),
            ("description", self.description.clone().into()),
            ("personality", self.personality.clone().into()),
            ("first_mes", self.first_mes.clone().into()),
            ("mes_example", self.mes_example.clone().into()),
            ("scenario", self.scenario.clone().into()),
            ("talkativeness", self.extensions.talkativeness.into()),
            ("fav", self.extensions.fav.into()),
            ("tags", self.tags.clone().into()),
            ("spec", "chara_card_v2".into()),
            ("spec_version", "2.0".into()),
            ("data", self.data_value()),
        ]));
        top
    }

    /// Applies `fields` into this card's V2 `data`, merging `extensions` and
    /// `extensions.depth_prompt` one level deep while preserving existing keys.
    #[must_use]
    pub fn apply_patch(&self, fields: Map<String, Value>) -> Self {
        let mut raw = self.to_value();
        if let Some(data) = raw.get_mut("data").and_then(Value::as_object_mut) {
            for (key, value) in fields {
                if key == "extensions" {
                    if let (Some(Value::Object(held)), Value::Object(given)) =
                        (data.get_mut("extensions"), value)
                    {
                        merge_extensions(held, given);
                    }
                    continue;
                }
                data.insert(key, value);
            }
        }
        Self::from_value(&raw)
    }

    fn data_value(&self) -> Value {
        let mut data = self.unknown_data.clone();
        data.extend(owned([
            ("name", self.name.clone().into()),
            ("description", self.description.clone().into()),
            ("personality", self.personality.clone().into()),
            ("scenario", self.scenario.clone().into()),
            ("first_mes", self.first_mes.clone().into()),
            ("mes_example", self.mes_example.clone().into()),
            ("creator_notes", self.creator_notes.clone().into()),
            ("system_prompt", self.system_prompt.clone().into()),
            (
                "post_history_instructions",
                self.post_history_instructions.clone().into(),
            ),
            (
                "alternate_greetings",
                self.alternate_greetings.clone().into(),
            ),
            ("tags", self.tags.clone().into()),
            ("creator", self.creator.clone().into()),
            ("character_version", self.character_version.clone().into()),
            ("extensions", self.extensions.to_value()),
        ]));
        if let Some(nickname) = &self.nickname {
            data.insert("nickname".to_owned(), nickname.clone().into());
        }
        if let Some(book) = &self.character_book {
            data.insert("character_book".to_owned(), book.clone());
        }
        Value::Object(data)
    }
}

impl Default for Extensions {
    fn default() -> Self {
        Self {
            talkativeness: DEFAULT_TALKATIVENESS,
            fav: false,
            world: String::new(),
            depth_prompt: DepthPrompt::default(),
            unknown: Map::new(),
        }
    }
}

impl Extensions {
    fn read(source: &Source<'_>) -> Self {
        let top_ext = source.top.get("extensions").and_then(Value::as_object);
        let data_ext = source
            .data
            .and_then(|fields| fields.get("extensions"))
            .and_then(Value::as_object);
        let mut unknown = Map::new();
        for fields in [top_ext, data_ext].into_iter().flatten() {
            unknown.extend(unknown_keys(fields, |key| EXTENSION_KEYS.contains(&key)));
        }
        Self {
            talkativeness: find_layered(data_ext, top_ext, "talkativeness", as_number)
                .or_else(|| source.number("talkativeness"))
                .unwrap_or(DEFAULT_TALKATIVENESS),
            fav: find_layered(data_ext, top_ext, "fav", as_flag)
                .or_else(|| source.flag("fav"))
                .unwrap_or(false),
            world: find_layered(data_ext, top_ext, "world", as_text).unwrap_or_default(),
            depth_prompt: DepthPrompt::read_layered(
                data_ext.and_then(|fields| fields.get("depth_prompt")),
                top_ext.and_then(|fields| fields.get("depth_prompt")),
            ),
            unknown,
        }
    }

    fn to_value(&self) -> Value {
        let mut fields = self.unknown.clone();
        fields.extend(owned([
            ("talkativeness", self.talkativeness.into()),
            ("fav", self.fav.into()),
            ("world", self.world.clone().into()),
            ("depth_prompt", self.depth_prompt.to_value()),
        ]));
        Value::Object(fields)
    }
}

impl Default for DepthPrompt {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            depth: DEFAULT_DEPTH,
            role: DEFAULT_ROLE.to_owned(),
            unknown: Map::new(),
        }
    }
}

impl DepthPrompt {
    fn read_layered(primary: Option<&Value>, fallback: Option<&Value>) -> Self {
        let primary = primary.and_then(Value::as_object);
        let fallback = fallback.and_then(Value::as_object);
        let mut unknown = Map::new();
        for fields in [fallback, primary].into_iter().flatten() {
            unknown.extend(unknown_keys(fields, |key| DEPTH_PROMPT_KEYS.contains(&key)));
        }
        Self {
            prompt: find_layered(primary, fallback, "prompt", as_text).unwrap_or_default(),
            depth: find_layered(primary, fallback, "depth", as_whole).unwrap_or(DEFAULT_DEPTH),
            role: find_layered(primary, fallback, "role", as_text)
                .unwrap_or_else(|| DEFAULT_ROLE.to_owned()),
            unknown,
        }
    }

    fn to_value(&self) -> Value {
        let mut fields = self.unknown.clone();
        fields.extend(owned([
            ("prompt", self.prompt.clone().into()),
            ("depth", self.depth.into()),
            ("role", self.role.clone().into()),
        ]));
        Value::Object(fields)
    }
}

fn find_layered<T>(
    primary: Option<&Map<String, Value>>,
    fallback: Option<&Map<String, Value>>,
    key: &str,
    parse: fn(Option<&Value>) -> Option<T>,
) -> Option<T> {
    [primary, fallback]
        .into_iter()
        .flatten()
        .filter_map(|fields| fields.get(key))
        .filter(|value| !value.is_null())
        .find_map(|value| parse(Some(value)))
}

/// Checks that every known V2 field in a patch object has the expected type
/// before it is merged onto a card.
pub fn validate_patch(fields: &Map<String, Value>) -> Result<(), &'static str> {
    for (key, value) in fields {
        validate_field(key, value)?;
    }
    Ok(())
}

fn validate_field(key: &str, value: &Value) -> Result<(), &'static str> {
    if TEXT_FIELDS.contains(&key) {
        return value
            .is_string()
            .then_some(())
            .ok_or("a card text field must be a string");
    }
    if LIST_FIELDS.contains(&key) {
        let valid = value
            .as_array()
            .is_some_and(|items| items.iter().all(Value::is_string));
        return valid
            .then_some(())
            .ok_or("a card list field must be an array of strings");
    }
    match key {
        "nickname" => (value.is_string() || value.is_null())
            .then_some(())
            .ok_or("nickname must be a string or null"),
        "character_book" => (value.is_object() || value.is_null())
            .then_some(())
            .ok_or("character_book must be a JSON object or null"),
        "extensions" => {
            let ext = value
                .as_object()
                .ok_or("extensions must be a JSON object")?;
            validate_extensions(ext)
        }
        _ => Ok(()),
    }
}

fn validate_extensions(ext: &Map<String, Value>) -> Result<(), &'static str> {
    if let Some(value) = ext.get("talkativeness") {
        let valid = as_number(Some(value)).is_some_and(f64::is_finite);
        if !valid {
            return Err("extensions.talkativeness must be a finite number");
        }
    }
    if let Some(value) = ext.get("fav")
        && !value.is_boolean()
    {
        return Err("extensions.fav must be a boolean");
    }
    if let Some(value) = ext.get("world")
        && !value.is_string()
    {
        return Err("extensions.world must be a string");
    }
    if let Some(value) = ext.get("depth_prompt") {
        let prompt = value
            .as_object()
            .ok_or("extensions.depth_prompt must be a JSON object")?;
        validate_depth_prompt(prompt)?;
    }
    Ok(())
}

fn validate_depth_prompt(prompt: &Map<String, Value>) -> Result<(), &'static str> {
    if let Some(value) = prompt.get("prompt")
        && !value.is_string()
    {
        return Err("extensions.depth_prompt.prompt must be a string");
    }
    if let Some(value) = prompt.get("depth")
        && as_whole(Some(value)).is_none()
    {
        return Err("extensions.depth_prompt.depth must be an integer");
    }
    if let Some(value) = prompt.get("role")
        && !value.is_string()
    {
        return Err("extensions.depth_prompt.role must be a string");
    }
    Ok(())
}

fn merge_extensions(held: &mut Map<String, Value>, given: Map<String, Value>) {
    for (key, value) in given {
        if key == "depth_prompt" {
            if let (Some(Value::Object(kept)), Value::Object(patch)) =
                (held.get_mut("depth_prompt"), value)
            {
                kept.extend(patch);
            }
            continue;
        }
        held.insert(key, value);
    }
}

struct Source<'a> {
    data: Option<&'a Map<String, Value>>,
    top: &'a Map<String, Value>,
}

impl<'a> Source<'a> {
    fn values(&self, key: &str) -> impl Iterator<Item = &'a Value> {
        [self.data, Some(self.top)]
            .into_iter()
            .flatten()
            .filter_map(move |fields| fields.get(key))
            .filter(|value| !value.is_null())
    }

    fn get(&self, key: &str) -> Option<&'a Value> {
        self.values(key).next()
    }

    fn opt_text(&self, key: &str) -> Option<String> {
        self.values(key).find_map(|value| as_text(Some(value)))
    }

    fn text(&self, key: &str) -> String {
        self.opt_text(key).unwrap_or_default()
    }

    fn list(&self, key: &str) -> Vec<String> {
        self.values(key)
            .find_map(|value| as_list(Some(value)))
            .unwrap_or_default()
    }

    fn number(&self, key: &str) -> Option<f64> {
        self.values(key).find_map(|value| as_number(Some(value)))
    }

    fn flag(&self, key: &str) -> Option<bool> {
        self.values(key).find_map(|value| as_flag(Some(value)))
    }
}

fn as_text(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_owned)
}

fn as_list(value: Option<&Value>) -> Option<Vec<String>> {
    let items = value?.as_array()?;
    Some(
        items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
    )
}

fn as_number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

fn as_whole(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

fn as_flag(value: Option<&Value>) -> Option<bool> {
    match value? {
        Value::Bool(flag) => Some(*flag),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

fn unknown_keys(fields: &Map<String, Value>, known: impl Fn(&str) -> bool) -> Map<String, Value> {
    fields
        .iter()
        .filter(|(key, _)| !known(key))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

fn owned<const N: usize>(pairs: [(&str, Value); N]) -> [(String, Value); N] {
    pairs.map(|(key, value)| (key.to_owned(), value))
}
