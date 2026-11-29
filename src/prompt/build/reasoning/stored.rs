use serde_json::{Map, Value};

use crate::format::chat::Message;

/// `extra.reasoning`: the reasoning itself.
const TEXT: &str = "reasoning";

/// `extra.reasoning_duration`: how long the model reasoned, in milliseconds.
const DURATION: &str = "reasoning_duration";

/// `extra.reasoning_type`: where the reasoning came from.
const KIND: &str = "reasoning_type";

/// Where a message's reasoning came from: `ReasoningType` of `reasoning.js`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    /// The model sent it apart from the text.
    Model,
    /// It was split out of the text by the template's markers.
    Parsed,
    /// Someone wrote it by hand.
    Manual,
    /// Someone changed what the model gave.
    Edited,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Parsed => "parsed",
            Self::Manual => "manual",
            Self::Edited => "edited",
        }
    }

    fn of(name: &str) -> Option<Self> {
        [Self::Model, Self::Parsed, Self::Manual, Self::Edited]
            .into_iter()
            .find(|kind| kind.name() == name)
    }
}

/// A message's reasoning as its `extra` keeps it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Reasoning {
    pub text: String,
    /// How long the model reasoned, in milliseconds.
    pub duration: Option<u64>,
    /// Where it came from, when the message says so in a way SillyTavern
    /// knows.
    pub kind: Option<Kind>,
}

impl Reasoning {
    /// The reasoning `message` keeps, or `None` when it keeps none. The
    /// zero-width space SillyTavern once stored for "no reasoning" counts as
    /// none.
    #[must_use]
    pub fn of(message: &Message<'_>) -> Option<Self> {
        Self::from_extra(message.extra()?)
    }

    /// The reasoning an `extra` object keeps.
    #[must_use]
    pub fn from_extra(extra: &Map<String, Value>) -> Option<Self> {
        let text = extra.get(TEXT)?.as_str()?;
        if text.is_empty() || text == "\u{200B}" {
            return None;
        }
        Some(Self {
            text: text.to_owned(),
            duration: extra.get(DURATION).and_then(Value::as_u64),
            kind: extra.get(KIND).and_then(Value::as_str).and_then(Kind::of),
        })
    }

    /// The keys to put in a message's `extra`.
    #[must_use]
    pub fn to_extra(&self) -> Map<String, Value> {
        let mut extra = Map::new();
        extra.insert(TEXT.to_owned(), Value::from(self.text.as_str()));
        if let Some(duration) = self.duration {
            extra.insert(DURATION.to_owned(), Value::from(duration));
        }
        if let Some(kind) = self.kind {
            extra.insert(KIND.to_owned(), Value::from(kind.name()));
        }
        extra
    }
}
