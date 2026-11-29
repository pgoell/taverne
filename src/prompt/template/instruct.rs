use serde_json::{Map, Value};

use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::engine::evaluate;

/// The name SillyTavern puts in for `{{name}}` when a message has no author,
/// in `formatInstructModeChat` and `getInstructStoppingSequences`.
const SYSTEM: &str = "System";

const NAME_MACRO: &str = "{{name}}";

/// When the author's name goes in front of a message's text, as SillyTavern's
/// `names_behavior_types`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Names {
    /// Never.
    None,
    /// For every author but the persona, and only when the chat has more than
    /// one of them. The default SillyTavern's `migrateInstructModeSettings`
    /// gives a template that names none.
    #[default]
    Force,
    /// For every author.
    Always,
}

impl Names {
    /// Reads the key. SillyTavern compares the stored string against `always`
    /// and `force` and treats anything else as naming none, so a value it does
    /// not know reads as [`Self::None`].
    fn read(value: &Value) -> Self {
        match value.as_str() {
            Some("always") => Self::Always,
            Some("force") => Self::Force,
            _ => Self::None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Force => "force",
            Self::Always => "always",
        }
    }
}

/// Which of the three kinds of message a line carries. SillyTavern's
/// `isUser` and `isNarrator` flags pick one of these.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    User,
    Assistant,
    /// A narrator note, which SillyTavern wraps in the system sequences.
    System,
}

/// Which variant of a sequence pair a line takes, SillyTavern's
/// `force_output_sequence`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Turn {
    #[default]
    Middle,
    /// The chat's opening turn.
    First,
    /// The turn the model is answering.
    Last,
}

/// One chat message to wrap in a template's sequences.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Line<'a> {
    /// The author's name, empty for a message with none.
    pub name: &'a str,
    pub text: &'a str,
    pub role: Role,
    pub turn: Turn,
    /// Whether the chat shows who speaks: SillyTavern's
    /// `selected_group || forceAvatar`, which makes [`Names::Force`] put the
    /// author's name in for everyone but the persona.
    pub many_authors: bool,
}

/// An instruct template: the sequences that go before and after each message
/// of a text completion prompt, and the options that decide how.
///
/// A file in `instruct/` reads into this shape and writes back out of it with
/// every key taverne does not know still in its place, so a preset that
/// nothing changed is written back byte for byte.
///
/// [`Self::default`] is what SillyTavern's `migrateInstructModeSettings` makes
/// of a template that names no key at all.
#[derive(Clone, Debug, PartialEq)]
pub struct Instruct {
    pub input_sequence: String,
    pub input_suffix: String,
    pub output_sequence: String,
    pub output_suffix: String,
    pub system_sequence: String,
    pub system_suffix: String,
    pub first_input_sequence: String,
    pub last_input_sequence: String,
    pub first_output_sequence: String,
    pub last_output_sequence: String,
    /// The sequence before the prompt that asks for a quiet, out-of-character
    /// answer.
    pub last_system_sequence: String,
    pub story_string_prefix: String,
    pub story_string_suffix: String,
    pub stop_sequence: String,
    /// The user turn SillyTavern inserts when a model needs one before it will
    /// answer.
    pub user_alignment_message: String,
    /// The pattern, in JavaScript's `/body/flags` notation, that picks this
    /// template by model name. taverne reads and writes it but matches nothing
    /// against it yet, because choosing a template belongs to the prompt
    /// builder and every template SillyTavern 1.19.0 ships leaves it empty.
    pub activation_regex: String,
    pub name: String,
    /// Whether a newline separates a sequence from the text it wraps.
    pub wrap: bool,
    /// Whether the sequences resolve their macros.
    pub r#macro: bool,
    pub names_behavior: Names,
    /// Whether a narrator note takes the input sequences instead of the system
    /// ones.
    pub system_same_as_user: bool,
    /// Whether the sequences join the stop sequence as stop strings.
    pub sequences_as_stop_strings: bool,
    /// Whether the dialogue examples skip the sequences.
    pub skip_examples: bool,
    /// The object this template was read from, empty for one taverne built
    /// itself. [`Self::to_value`] starts from it and writes the fields above
    /// over it, so every key keeps its place and the ones taverne does not know
    /// survive a round trip.
    pub original: Map<String, Value>,
}

impl Default for Instruct {
    fn default() -> Self {
        Self::from_value(&Value::Object(Map::new()))
    }
}

impl Instruct {
    /// Reads a template. A missing key falls back to the default
    /// `migrateInstructModeSettings` gives it, and the two keys that function
    /// renames, `separator_sequence` and `names`, are read under their old
    /// names; unlike SillyTavern, taverne leaves them in the object so a write
    /// puts them back.
    pub fn from_value(raw: &Value) -> Self {
        let empty = Map::new();
        let fields = raw.as_object().unwrap_or(&empty);
        let text = |key: &str| as_text(fields.get(key)).unwrap_or_default();
        let flag = |key: &str| as_flag(fields.get(key)).unwrap_or(false);
        Self {
            input_sequence: text("input_sequence"),
            input_suffix: text("input_suffix"),
            output_sequence: text("output_sequence"),
            output_suffix: as_text(fields.get("output_suffix"))
                .or_else(|| as_text(fields.get("separator_sequence")))
                .unwrap_or_default(),
            system_sequence: text("system_sequence"),
            system_suffix: text("system_suffix"),
            first_input_sequence: text("first_input_sequence"),
            last_input_sequence: text("last_input_sequence"),
            first_output_sequence: text("first_output_sequence"),
            last_output_sequence: text("last_output_sequence"),
            last_system_sequence: text("last_system_sequence"),
            story_string_prefix: text("story_string_prefix"),
            story_string_suffix: text("story_string_suffix"),
            stop_sequence: text("stop_sequence"),
            user_alignment_message: text("user_alignment_message"),
            activation_regex: text("activation_regex"),
            name: text("name"),
            wrap: flag("wrap"),
            r#macro: flag("macro"),
            names_behavior: read_names(fields),
            system_same_as_user: flag("system_same_as_user"),
            sequences_as_stop_strings: as_flag(fields.get("sequences_as_stop_strings"))
                .unwrap_or(true),
            skip_examples: flag("skip_examples"),
            original: fields.clone(),
        }
    }

    /// The template as an object, with every key the file carried still in its
    /// place and the known ones holding this template's values.
    pub fn to_value(&self) -> Value {
        let mut fields = self.original.clone();
        for (key, value) in self.known() {
            fields.insert(key.to_owned(), value);
        }
        Value::Object(fields)
    }

    /// Every key taverne knows, in the order the presets shipped with
    /// SillyTavern 1.19.0 write them. A template read from a file keeps that
    /// file's order instead; this one orders a template taverne built itself.
    fn known(&self) -> [(&'static str, Value); 23] {
        let text = |value: &String| Value::String(value.clone());
        [
            ("input_sequence", text(&self.input_sequence)),
            ("output_sequence", text(&self.output_sequence)),
            ("last_output_sequence", text(&self.last_output_sequence)),
            ("system_sequence", text(&self.system_sequence)),
            ("stop_sequence", text(&self.stop_sequence)),
            ("wrap", self.wrap.into()),
            ("macro", self.r#macro.into()),
            ("names_behavior", self.names_behavior.as_str().into()),
            ("activation_regex", text(&self.activation_regex)),
            ("first_output_sequence", text(&self.first_output_sequence)),
            ("skip_examples", self.skip_examples.into()),
            ("output_suffix", text(&self.output_suffix)),
            ("input_suffix", text(&self.input_suffix)),
            ("system_suffix", text(&self.system_suffix)),
            ("user_alignment_message", text(&self.user_alignment_message)),
            ("system_same_as_user", self.system_same_as_user.into()),
            ("last_system_sequence", text(&self.last_system_sequence)),
            ("first_input_sequence", text(&self.first_input_sequence)),
            ("last_input_sequence", text(&self.last_input_sequence)),
            (
                "sequences_as_stop_strings",
                self.sequences_as_stop_strings.into(),
            ),
            ("story_string_prefix", text(&self.story_string_prefix)),
            ("story_string_suffix", text(&self.story_string_suffix)),
            ("name", text(&self.name)),
        ]
    }

    /// `line` wrapped in this template's sequences, as SillyTavern's
    /// `formatInstructModeChat` writes it. `context` holds the persona and
    /// character names and the values the sequences' macros read, and
    /// `variables` the stores they read and write.
    ///
    /// ```
    /// use taverne::prompt::macros::context::Context;
    /// use taverne::prompt::macros::context::variables::Variables;
    /// use taverne::prompt::template::instruct::{Instruct, Line, Role, Turn};
    ///
    /// let chatml = serde_json::json!({
    ///     "input_sequence": "<|im_start|>user",
    ///     "input_suffix": "<|im_end|>\n",
    ///     "output_sequence": "<|im_start|>{{char}}",
    ///     "output_suffix": "<|im_end|>\n",
    ///     "wrap": true,
    ///     "macro": true,
    ///     "names_behavior": "none",
    /// });
    /// let template = Instruct::from_value(&chatml);
    /// let context = Context {
    ///     char: "Bob".to_owned(),
    ///     ..Context::default()
    /// };
    /// let line = Line {
    ///     name: "Bob",
    ///     text: "Hello.",
    ///     role: Role::Assistant,
    ///     turn: Turn::Middle,
    ///     many_authors: false,
    /// };
    /// assert_eq!(
    ///     template.format(&line, &context, &mut Variables::default()),
    ///     "<|im_start|>Bob\nHello.<|im_end|>\n",
    /// );
    /// ```
    pub fn format(&self, line: &Line<'_>, context: &Context, variables: &mut Variables) -> String {
        let mut prefix = self.prefix(line).to_owned();
        let mut suffix = self.suffix(line).to_owned();
        if self.r#macro {
            let name = if line.name.is_empty() {
                SYSTEM
            } else {
                line.name
            };
            prefix = replace_name(&evaluate(&prefix, context, variables), name);
            suffix = replace_name(&evaluate(&suffix, context, variables), name);
        }
        if suffix.is_empty() && self.wrap {
            suffix = "\n".to_owned();
        }
        let body = if self.names(line, &context.user) {
            format!("{}: {}{suffix}", line.name, line.text)
        } else {
            format!("{}{suffix}", line.text)
        };
        let separator = if self.wrap { "\n" } else { "" };
        [prefix.as_str(), body.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(separator)
    }

    /// The strings a text completion has to stop at, as SillyTavern's
    /// `getInstructStoppingSequences` builds them for a template on its own:
    /// the stop sequence, and the message sequences too when
    /// [`Self::sequences_as_stop_strings`] is set. A multi-line sequence
    /// becomes one string per line, a repeated line is dropped, and a line of
    /// whitespace only is left out.
    ///
    /// The chat start and example separator SillyTavern adds here come from the
    /// context template, which issue #37 covers.
    pub fn stop_sequences(&self, context: &Context, variables: &mut Variables) -> Vec<String> {
        let mut parts = vec![self.stop_sequence.clone()];
        if self.sequences_as_stop_strings {
            parts.extend([
                replace_name(&self.input_sequence, &context.user),
                replace_name(&self.output_sequence, &context.char),
                replace_name(&self.first_output_sequence, &context.char),
                replace_name(&self.last_output_sequence, &context.char),
                replace_name(&self.system_sequence, SYSTEM),
                replace_name(&self.last_system_sequence, SYSTEM),
            ]);
        }
        let joined = parts.join("\n");
        let mut seen: Vec<&str> = Vec::new();
        let mut found = Vec::new();
        for line in joined.split('\n') {
            if seen.contains(&line) {
                continue;
            }
            seen.push(line);
            if line.trim().is_empty() {
                continue;
            }
            let wrapped = if self.wrap {
                format!("\n{line}")
            } else {
                line.to_owned()
            };
            found.push(if self.r#macro {
                evaluate(&wrapped, context, variables)
            } else {
                wrapped
            });
        }
        found
    }

    fn prefix(&self, line: &Line<'_>) -> &str {
        let (variant, fallback) = match (line.role, line.turn) {
            (Role::System, _) if self.system_same_as_user => ("", &self.input_sequence),
            (Role::System, _) => ("", &self.system_sequence),
            (Role::User, Turn::First) => (self.first_input_sequence.as_str(), &self.input_sequence),
            (Role::User, Turn::Last) => (self.last_input_sequence.as_str(), &self.input_sequence),
            (Role::User, Turn::Middle) => ("", &self.input_sequence),
            (Role::Assistant, Turn::First) => {
                (self.first_output_sequence.as_str(), &self.output_sequence)
            }
            (Role::Assistant, Turn::Last) => {
                (self.last_output_sequence.as_str(), &self.output_sequence)
            }
            (Role::Assistant, Turn::Middle) => ("", &self.output_sequence),
        };
        if variant.is_empty() {
            fallback
        } else {
            variant
        }
    }

    fn suffix(&self, line: &Line<'_>) -> &str {
        match line.role {
            Role::System if self.system_same_as_user => &self.input_suffix,
            Role::System => &self.system_suffix,
            Role::User => &self.input_suffix,
            Role::Assistant => &self.output_suffix,
        }
    }

    fn names(&self, line: &Line<'_>, user: &str) -> bool {
        if line.name.is_empty() || line.role == Role::System {
            return false;
        }
        match self.names_behavior {
            Names::None => false,
            Names::Force => line.many_authors && line.name != user,
            Names::Always => true,
        }
    }
}

/// `names_behavior`, or what `migrateInstructModeSettings` makes of the older
/// `names` and `names_force_groups` pair when it is missing.
fn read_names(fields: &Map<String, Value>) -> Names {
    if let Some(key) = fields.get("names_behavior") {
        return Names::read(key);
    }
    match as_flag(fields.get("names")) {
        None => Names::Force,
        Some(true) => Names::Always,
        Some(false) if as_flag(fields.get("names_force_groups")) == Some(true) => Names::Force,
        Some(false) => Names::None,
    }
}

/// `text` with every `{{name}}`, in any case, replaced by `name`. The engine
/// leaves the call alone, because SillyTavern fills it per message rather than
/// from the macro environment.
pub(crate) fn replace_name(text: &str, name: &str) -> String {
    let mut found = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = find_name(rest) {
        found.push_str(&rest[..at]);
        found.push_str(name);
        rest = &rest[at + NAME_MACRO.len()..];
    }
    found.push_str(rest);
    found
}

fn find_name(text: &str) -> Option<usize> {
    text.as_bytes()
        .windows(NAME_MACRO.len())
        .position(|window| window.eq_ignore_ascii_case(NAME_MACRO.as_bytes()))
}

fn as_text(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_owned)
}

fn as_flag(value: Option<&Value>) -> Option<bool> {
    match value? {
        Value::Bool(flag) => Some(*flag),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}
