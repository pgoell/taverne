use serde_json::{Map, Value};

/// A system prompt, the shape of a file in `sysprompt/`.
///
/// Every key the file carried is kept, so a write puts each one back where it
/// was with the value it had.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sysprompt {
    pub name: String,
    pub content: String,
    pub post_history: String,
    /// The file as it was read. [`Self::to_fields`] writes the three fields
    /// over it, so a key taverne does not know keeps its place and its value.
    kept: Map<String, Value>,
}

impl Sysprompt {
    /// Reads a system prompt. A missing or ill-typed field reads as empty, as
    /// SillyTavern's `sysprompt.js` falls back to `''`
    /// (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/sysprompt.js>).
    pub fn from_fields(fields: &Map<String, Value>) -> Self {
        Self {
            name: text(fields, "name"),
            content: text(fields, "content"),
            post_history: text(fields, "post_history"),
            kept: fields.clone(),
        }
    }

    /// The prompt as a preset folder writes it: the keys the file carried, the
    /// three fields over them, and any of the three the file lacked added at
    /// the end.
    pub fn to_fields(&self) -> Map<String, Value> {
        let mut fields = self.kept.clone();
        for (key, value) in [
            ("name", &self.name),
            ("content", &self.content),
            ("post_history", &self.post_history),
        ] {
            fields.insert(key.to_owned(), value.clone().into());
        }
        fields
    }
}

fn text(fields: &Map<String, Value>, key: &str) -> String {
    fields
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}
