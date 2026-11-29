use serde_json::{Map, Value};

use crate::store::settings::file::Settings as File;

/// Where `settings.json` keeps the reasoning settings.
const AT: [&str; 2] = ["power_user", "reasoning"];

/// What marks reasoning inside a reply: a file of the `reasoning/` folder, or
/// the copy of one the settings keep.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Template {
    pub name: String,
    /// What stands before the reasoning.
    pub prefix: String,
    /// What stands after it.
    pub suffix: String,
    /// What stands between the suffix and the answer when reasoning goes back
    /// into a prompt.
    pub separator: String,
}

impl Default for Template {
    /// `DeepSeek`, the template `power_user.reasoning` starts with.
    fn default() -> Self {
        Self {
            name: "DeepSeek".to_owned(),
            prefix: "<think>\n".to_owned(),
            suffix: "\n</think>".to_owned(),
            separator: "\n\n".to_owned(),
        }
    }
}

impl Template {
    /// The template a file holds. A key the file leaves out is empty, as a
    /// template without a separator sends none.
    #[must_use]
    pub fn from_fields(fields: &Map<String, Value>) -> Self {
        let text = |key: &str| {
            fields
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        Self {
            name: text("name"),
            prefix: text("prefix"),
            suffix: text("suffix"),
            separator: text("separator"),
        }
    }
}

/// `power_user.reasoning`: the template in use and what is done with it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Settings {
    pub template: Template,
    /// `auto_parse`: whether reasoning the reply marks with the template is
    /// split out of its text.
    pub auto_parse: bool,
    /// `add_to_prompts`: whether earlier reasoning goes back into the prompt.
    pub add_to_prompts: bool,
    /// `max_additions`: how many of the newest messages bring their reasoning
    /// back.
    pub max_additions: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            template: Template::default(),
            auto_parse: false,
            add_to_prompts: false,
            max_additions: 1,
        }
    }
}

impl Settings {
    /// The settings `file` keeps, each key it leaves out at SillyTavern's
    /// default.
    #[must_use]
    pub fn read(file: &File) -> Self {
        let defaults = Self::default();
        let Some(fields) = file.at(&AT).and_then(Value::as_object) else {
            return defaults;
        };
        let text = |key: &str, default: String| {
            fields
                .get(key)
                .and_then(Value::as_str)
                .map_or(default, str::to_owned)
        };
        let switch =
            |key: &str, default: bool| fields.get(key).and_then(Value::as_bool).unwrap_or(default);
        Self {
            template: Template {
                name: text("name", defaults.template.name),
                prefix: text("prefix", defaults.template.prefix),
                suffix: text("suffix", defaults.template.suffix),
                separator: text("separator", defaults.template.separator),
            },
            auto_parse: switch("auto_parse", defaults.auto_parse),
            add_to_prompts: switch("add_to_prompts", defaults.add_to_prompts),
            max_additions: fields
                .get("max_additions")
                .and_then(Value::as_u64)
                .and_then(|count| usize::try_from(count).ok())
                .unwrap_or(defaults.max_additions),
        }
    }
}
