use serde_json::{Map, Value};

/// The character id SillyTavern keeps the prompt order under. Its prompt
/// manager runs the `global` strategy with `dummyId: 100001`, so it reads this
/// list and no other, and falls back to no other character's order
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/openai.js>).
pub const ORDER_CHARACTER: i64 = 100_001;

const DEFAULT_TEMPERATURE: f64 = 1.0;
const DEFAULT_TOP_P: f64 = 1.0;
const DEFAULT_REPETITION_PENALTY: f64 = 1.0;
const DEFAULT_MAX_CONTEXT: i64 = 4095;
const DEFAULT_MAX_TOKENS: i64 = 300;

const DEFAULT_ROLE: &str = "system";
const DEFAULT_INJECTION_POSITION: i64 = 0;
const DEFAULT_INJECTION_DEPTH: i64 = 4;
const DEFAULT_INJECTION_ORDER: i64 = 100;

const PRESET_KEYS: [&str; 12] = [
    "temperature",
    "frequency_penalty",
    "presence_penalty",
    "top_p",
    "top_k",
    "top_a",
    "min_p",
    "repetition_penalty",
    "openai_max_context",
    "openai_max_tokens",
    "prompts",
    "prompt_order",
];

const PROMPT_KEYS: [&str; 10] = [
    "identifier",
    "name",
    "role",
    "content",
    "system_prompt",
    "marker",
    "injection_position",
    "injection_depth",
    "injection_order",
    "forbid_overrides",
];

/// A chat completion preset, one file of SillyTavern's `OpenAI Settings`: the
/// sampler settings, the prompts, and the order they go into the request in.
/// Every key taverne does not know is kept, and a write puts each key back
/// where the file had it, so a preset taverne saved differs from the one it
/// read only where something changed.
///
/// A write carries every key taverne knows, as SillyTavern's save endpoint
/// writes the whole settings object whatever the file it read held. A
/// [`Prompt`] is the other way round, because SillyTavern's prompts are
/// sparse.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub temperature: f64,
    pub frequency_penalty: f64,
    pub presence_penalty: f64,
    pub top_p: f64,
    pub top_k: i64,
    pub top_a: f64,
    pub min_p: f64,
    pub repetition_penalty: f64,
    pub openai_max_context: i64,
    pub openai_max_tokens: i64,
    pub prompts: Vec<Prompt>,
    /// One order list per character id. SillyTavern reads only the list for
    /// [`ORDER_CHARACTER`]; [`Preset::order`] is that one.
    pub prompt_order: Vec<PromptOrder>,
    /// The keys taverne does not know, in the order the file had them.
    pub unknown: Map<String, Value>,
    /// Every key the file had, taverne's own among them, in order. A write
    /// puts each of these back in its place and appends the rest.
    pub keys: Vec<String>,
}

/// One prompt of a [`Preset`]. SillyTavern leaves out a key whose value is its
/// default, so a marker prompt carries no `role` or `content` at all, and a
/// write leaves out a key the file left out while its value is still the
/// default.
#[derive(Clone, Debug, PartialEq)]
pub struct Prompt {
    pub identifier: String,
    pub name: String,
    pub role: String,
    pub content: String,
    pub system_prompt: bool,
    /// Whether SillyTavern fills this prompt in from the chat rather than from
    /// `content`, as it does for the chat history and the card's fields.
    pub marker: bool,
    /// 0 to leave the prompt where the order puts it, 1 to inject it
    /// [`Self::injection_depth`] messages from the end of the chat.
    pub injection_position: i64,
    pub injection_depth: i64,
    pub injection_order: i64,
    pub forbid_overrides: bool,
    /// The keys taverne does not know, in the order the file had them.
    pub unknown: Map<String, Value>,
    /// Every key the file had, taverne's own among them, in order.
    pub keys: Vec<String>,
}

/// The order the prompts of a [`Preset`] go into the request in, for one
/// character id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PromptOrder {
    pub character_id: i64,
    pub order: Vec<OrderEntry>,
}

/// One entry of a [`PromptOrder`]: which prompt, and whether it is on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OrderEntry {
    pub identifier: String,
    pub enabled: bool,
}

impl Default for Preset {
    fn default() -> Self {
        Self {
            temperature: DEFAULT_TEMPERATURE,
            frequency_penalty: 0.0,
            presence_penalty: 0.0,
            top_p: DEFAULT_TOP_P,
            top_k: 0,
            top_a: 0.0,
            min_p: 0.0,
            repetition_penalty: DEFAULT_REPETITION_PENALTY,
            openai_max_context: DEFAULT_MAX_CONTEXT,
            openai_max_tokens: DEFAULT_MAX_TOKENS,
            prompts: Vec::new(),
            prompt_order: Vec::new(),
            unknown: Map::new(),
            keys: Vec::new(),
        }
    }
}

impl Preset {
    /// Reads a preset, falling back to SillyTavern's default for every key the
    /// file lacks or types wrongly.
    pub fn from_fields(fields: &Map<String, Value>) -> Self {
        let fallback = Self::default();
        Self {
            temperature: number(fields, "temperature", fallback.temperature),
            frequency_penalty: number(fields, "frequency_penalty", fallback.frequency_penalty),
            presence_penalty: number(fields, "presence_penalty", fallback.presence_penalty),
            top_p: number(fields, "top_p", fallback.top_p),
            top_k: whole(fields, "top_k", fallback.top_k),
            top_a: number(fields, "top_a", fallback.top_a),
            min_p: number(fields, "min_p", fallback.min_p),
            repetition_penalty: number(fields, "repetition_penalty", fallback.repetition_penalty),
            openai_max_context: whole(fields, "openai_max_context", fallback.openai_max_context),
            openai_max_tokens: whole(fields, "openai_max_tokens", fallback.openai_max_tokens),
            prompts: items(fields, "prompts", Prompt::from_value),
            prompt_order: items(fields, "prompt_order", PromptOrder::from_value),
            unknown: unknown_keys(fields, &PRESET_KEYS),
            keys: fields.keys().cloned().collect(),
        }
    }

    /// The preset as SillyTavern's save endpoint would write it.
    pub fn to_fields(&self) -> Map<String, Value> {
        let mut out = Fields::whole(&self.keys, &self.unknown);
        let fallback = Self::default();
        out.put_number("temperature", self.temperature, fallback.temperature);
        out.put_number(
            "frequency_penalty",
            self.frequency_penalty,
            fallback.frequency_penalty,
        );
        out.put_number(
            "presence_penalty",
            self.presence_penalty,
            fallback.presence_penalty,
        );
        out.put_number("top_p", self.top_p, fallback.top_p);
        out.put_whole("top_k", self.top_k, fallback.top_k);
        out.put_number("top_a", self.top_a, fallback.top_a);
        out.put_number("min_p", self.min_p, fallback.min_p);
        out.put_number(
            "repetition_penalty",
            self.repetition_penalty,
            fallback.repetition_penalty,
        );
        out.put_whole(
            "openai_max_context",
            self.openai_max_context,
            fallback.openai_max_context,
        );
        out.put_whole(
            "openai_max_tokens",
            self.openai_max_tokens,
            fallback.openai_max_tokens,
        );
        out.put_list("prompts", &self.prompts, Prompt::to_value);
        out.put_list("prompt_order", &self.prompt_order, PromptOrder::to_value);
        out.finish()
    }

    /// The order SillyTavern reads: the list for [`ORDER_CHARACTER`], or
    /// nothing when the preset holds no list for it.
    pub fn order(&self) -> &[OrderEntry] {
        self.prompt_order
            .iter()
            .find(|list| list.character_id == ORDER_CHARACTER)
            .map_or(&[], |list| &list.order)
    }

    /// Whether SillyTavern would send the prompt `identifier`. The answer
    /// comes from the order list for [`ORDER_CHARACTER`] alone; the prompt
    /// itself does not say whether it is on.
    pub fn is_enabled(&self, identifier: &str) -> bool {
        self.order()
            .iter()
            .any(|entry| entry.identifier == identifier && entry.enabled)
    }

    /// The prompt `identifier`, the first of that identifier when the preset
    /// holds more than one.
    pub fn prompt(&self, identifier: &str) -> Option<&Prompt> {
        self.prompts
            .iter()
            .find(|prompt| prompt.identifier == identifier)
    }

    /// The prompts SillyTavern would send, in order: every entry of
    /// [`Self::order`] that is on, as its prompt. An entry naming a prompt the
    /// preset does not hold is left out, as `getPromptsForCharacter` drops it.
    pub fn enabled_prompts(&self) -> Vec<&Prompt> {
        self.order()
            .iter()
            .filter(|entry| entry.enabled)
            .filter_map(|entry| self.prompt(&entry.identifier))
            .collect()
    }
}

impl Default for Prompt {
    fn default() -> Self {
        Self {
            identifier: String::new(),
            name: String::new(),
            role: DEFAULT_ROLE.to_owned(),
            content: String::new(),
            system_prompt: false,
            marker: false,
            injection_position: DEFAULT_INJECTION_POSITION,
            injection_depth: DEFAULT_INJECTION_DEPTH,
            injection_order: DEFAULT_INJECTION_ORDER,
            forbid_overrides: false,
            unknown: Map::new(),
            keys: Vec::new(),
        }
    }
}

impl Prompt {
    fn from_value(raw: &Value) -> Self {
        let empty = Map::new();
        let fields = raw.as_object().unwrap_or(&empty);
        let fallback = Self::default();
        Self {
            identifier: text(fields, "identifier", &fallback.identifier),
            name: text(fields, "name", &fallback.name),
            role: text(fields, "role", &fallback.role),
            content: text(fields, "content", &fallback.content),
            system_prompt: flag(fields, "system_prompt", fallback.system_prompt),
            marker: flag(fields, "marker", fallback.marker),
            injection_position: whole(fields, "injection_position", fallback.injection_position),
            injection_depth: whole(fields, "injection_depth", fallback.injection_depth),
            injection_order: whole(fields, "injection_order", fallback.injection_order),
            forbid_overrides: flag(fields, "forbid_overrides", fallback.forbid_overrides),
            unknown: unknown_keys(fields, &PROMPT_KEYS),
            keys: fields.keys().cloned().collect(),
        }
    }

    fn to_value(&self) -> Value {
        let mut out = Fields::sparse(&self.keys, &self.unknown);
        let fallback = Self::default();
        out.always("identifier", self.identifier.clone().into());
        out.put_text("name", &self.name, &fallback.name);
        out.put_text("role", &self.role, &fallback.role);
        out.put_text("content", &self.content, &fallback.content);
        out.put_flag("system_prompt", self.system_prompt, fallback.system_prompt);
        out.put_flag("marker", self.marker, fallback.marker);
        out.put_whole(
            "injection_position",
            self.injection_position,
            fallback.injection_position,
        );
        out.put_whole(
            "injection_depth",
            self.injection_depth,
            fallback.injection_depth,
        );
        out.put_whole(
            "injection_order",
            self.injection_order,
            fallback.injection_order,
        );
        out.put_flag(
            "forbid_overrides",
            self.forbid_overrides,
            fallback.forbid_overrides,
        );
        Value::Object(out.finish())
    }
}

impl PromptOrder {
    fn from_value(raw: &Value) -> Self {
        let empty = Map::new();
        let fields = raw.as_object().unwrap_or(&empty);
        Self {
            character_id: whole(fields, "character_id", 0),
            order: items(fields, "order", OrderEntry::from_value),
        }
    }

    fn to_value(&self) -> Value {
        Value::Object(
            [
                ("character_id".to_owned(), self.character_id.into()),
                (
                    "order".to_owned(),
                    self.order.iter().map(OrderEntry::to_value).collect(),
                ),
            ]
            .into_iter()
            .collect(),
        )
    }
}

impl OrderEntry {
    fn from_value(raw: &Value) -> Self {
        let empty = Map::new();
        let fields = raw.as_object().unwrap_or(&empty);
        Self {
            identifier: text(fields, "identifier", ""),
            enabled: flag(fields, "enabled", false),
        }
    }

    fn to_value(&self) -> Value {
        Value::Object(
            [
                ("identifier".to_owned(), self.identifier.clone().into()),
                ("enabled".to_owned(), self.enabled.into()),
            ]
            .into_iter()
            .collect(),
        )
    }
}

/// The object a write builds. `keys` is the order the file had, so a key the
/// file held goes back in its place and the rest follow it.
struct Fields<'a> {
    keys: &'a [String],
    unknown: &'a Map<String, Value>,
    mine: Map<String, Value>,
    sparse: bool,
}

impl<'a> Fields<'a> {
    /// Writes every key taverne knows, as SillyTavern's save endpoint writes
    /// the whole settings object whatever the file it read held.
    fn whole(keys: &'a [String], unknown: &'a Map<String, Value>) -> Self {
        Self {
            keys,
            unknown,
            mine: Map::new(),
            sparse: false,
        }
    }

    /// Leaves out a key the file left out whose value is still the default,
    /// which is how SillyTavern's prompts carry only what they need: a marker
    /// prompt has no `role` and no `content` at all.
    fn sparse(keys: &'a [String], unknown: &'a Map<String, Value>) -> Self {
        Self {
            sparse: true,
            ..Self::whole(keys, unknown)
        }
    }

    fn always(&mut self, key: &str, value: Value) {
        self.mine.insert(key.to_owned(), value);
    }

    fn put_text(&mut self, key: &str, value: &str, default: &str) {
        self.put(key, value != default, || value.into());
    }

    /// JavaScript has one number type, so `JSON.stringify` writes a whole
    /// number with no fraction and `1.0` would not match the `1` the file
    /// holds.
    fn put_number(&mut self, key: &str, value: f64, default: f64) {
        self.put(key, value != default, || {
            let rounded = value as i64;
            if value == rounded as f64 {
                rounded.into()
            } else {
                value.into()
            }
        });
    }

    fn put_whole(&mut self, key: &str, value: i64, default: i64) {
        self.put(key, value != default, || value.into());
    }

    fn put_flag(&mut self, key: &str, value: bool, default: bool) {
        self.put(key, value != default, || value.into());
    }

    fn put_list<T>(&mut self, key: &str, items: &[T], each: impl Fn(&T) -> Value) {
        self.put(key, !items.is_empty(), || items.iter().map(each).collect());
    }

    fn put(&mut self, key: &str, differs: bool, value: impl FnOnce() -> Value) {
        if !self.sparse || differs || self.keys.iter().any(|had| had == key) {
            self.always(key, value());
        }
    }

    fn finish(self) -> Map<String, Value> {
        let Self {
            keys,
            unknown,
            mine,
            sparse: _,
        } = self;
        let mut out = Map::new();
        for key in keys {
            if let Some(value) = mine.get(key).or_else(|| unknown.get(key)) {
                out.insert(key.clone(), value.clone());
            }
        }
        for (key, value) in mine {
            out.entry(key).or_insert(value);
        }
        for (key, value) in unknown {
            out.entry(key.clone()).or_insert(value.clone());
        }
        out
    }
}

fn text(fields: &Map<String, Value>, key: &str, default: &str) -> String {
    fields
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or(default)
        .to_owned()
}

fn number(fields: &Map<String, Value>, key: &str, default: f64) -> f64 {
    fields.get(key).and_then(Value::as_f64).unwrap_or(default)
}

fn whole(fields: &Map<String, Value>, key: &str, default: i64) -> i64 {
    fields.get(key).and_then(Value::as_i64).unwrap_or(default)
}

fn flag(fields: &Map<String, Value>, key: &str, default: bool) -> bool {
    fields.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn items<T>(fields: &Map<String, Value>, key: &str, each: impl Fn(&Value) -> T) -> Vec<T> {
    fields
        .get(key)
        .and_then(Value::as_array)
        .map(|list| list.iter().map(each).collect())
        .unwrap_or_default()
}

fn unknown_keys(fields: &Map<String, Value>, known: &[&str]) -> Map<String, Value> {
    fields
        .iter()
        .filter(|(key, _)| !known.contains(&key.as_str()))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}
