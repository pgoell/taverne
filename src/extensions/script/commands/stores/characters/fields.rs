//! The card fields the character commands read and write, as one table.
//!
//! SillyTavern names the same field twice: `/char-create` and `/char-update`
//! take `firstMessage` while `/char-get field=` takes the card's own
//! `first_mes` (`getCharacterFieldArgs` and `getCharacterDataCallback` of
//! `public/scripts/slash-commands.js`). One row carries both names and the
//! field's type, so a field is added in one place and the three commands
//! follow.

use serde_json::Value;

use crate::extensions::script::commands::{Arg, Kind};

use crate::extensions::script::commands::is_on;
use crate::format::card::Card;

/// How the text a script writes becomes a card value, and back.
enum Access {
    /// Text, as it stands.
    Text(fn(&Card) -> &String, fn(&mut Card) -> &mut String),
    /// A comma-separated list of names, each trimmed, the empty ones left out.
    List(fn(&Card) -> &Vec<String>, fn(&mut Card) -> &mut Vec<String>),
    /// A fraction, JavaScript's `parseFloat`. Text that is no number leaves
    /// the field as it was, as SillyTavern's `isNaN` check does.
    Fraction(fn(&Card) -> &f64, fn(&mut Card) -> &mut f64),
    /// A whole number, `parseInt`.
    Whole(fn(&Card) -> &i64, fn(&mut Card) -> &mut i64),
    /// A flag, `isTrueBoolean`.
    Flag(fn(&Card) -> &bool, fn(&mut Card) -> &mut bool),
}

impl Access {
    const fn kind(&self) -> Kind {
        match self {
            Self::Text(..) => Kind::Text,
            Self::List(..) => Kind::List,
            Self::Fraction(..) | Self::Whole(..) => Kind::Number,
            Self::Flag(..) => Kind::Bool,
        }
    }
}

/// One field of a card: what the commands call it, and how it is read and
/// written.
pub(super) struct Field {
    /// The name `/char-create` and `/char-update` take it under.
    pub(super) arg: &'static str,
    /// The name the card holds it under, which `/char-get field=` takes.
    pub(super) key: &'static str,
    access: Access,
}

impl Field {
    /// The field's value, as JSON so that a list stays a list.
    pub(super) fn read(&self, card: &Card) -> Value {
        match self.access {
            Access::Text(read, _) => Value::from(read(card).as_str()),
            Access::List(read, _) => Value::from(read(card).clone()),
            Access::Fraction(read, _) => Value::from(*read(card)),
            Access::Whole(read, _) => Value::from(*read(card)),
            Access::Flag(read, _) => Value::from(*read(card)),
        }
    }

    /// Writes `value` into the card, reading it as the field's own type.
    pub(super) fn write(&self, card: &mut Card, value: &str) {
        match self.access {
            Access::Text(_, write) => *write(card) = value.to_owned(),
            Access::List(_, write) => *write(card) = list(value),
            Access::Fraction(_, write) => {
                if let Ok(found) = value.trim().parse() {
                    *write(card) = found;
                }
            }
            Access::Whole(_, write) => {
                if let Ok(found) = value.trim().parse() {
                    *write(card) = found;
                }
            }
            Access::Flag(_, write) => *write(card) = is_on(value),
        }
    }
}

/// The field `name` names, by either of its two names.
pub(super) fn field(name: &str) -> Option<&'static Field> {
    FIELDS
        .iter()
        .find(|field| field.arg == name || field.key == name)
}

/// A comma-separated list as SillyTavern reads one for `tags`: each part
/// trimmed, the empty ones left out.
pub(super) fn list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|part| part.trim().to_owned())
        .filter(|part| !part.is_empty())
        .collect()
}

writable_fields! {
    update: "char",
    create: [],
    "name" => Access::Text(|card| &card.name, |card| &mut card.name),
    "description" => Access::Text(|card| &card.description, |card| &mut card.description),
    "personality" => Access::Text(|card| &card.personality, |card| &mut card.personality),
    "scenario" => Access::Text(|card| &card.scenario, |card| &mut card.scenario),
    "firstMessage" | "first_mes" => Access::Text(|card| &card.first_mes, |card| &mut card.first_mes),
    "messageExamples" | "mes_example" => Access::Text(|card| &card.mes_example, |card| &mut card.mes_example),
    "creatorNotes" | "creator_notes" => Access::Text(|card| &card.creator_notes, |card| &mut card.creator_notes),
    "systemPrompt" | "system_prompt" => Access::Text(|card| &card.system_prompt, |card| &mut card.system_prompt),
    "postHistoryInstructions" | "post_history_instructions" => Access::Text(
        |card| &card.post_history_instructions,
        |card| &mut card.post_history_instructions,
    ),
    "creator" => Access::Text(|card| &card.creator, |card| &mut card.creator),
    "characterVersion" | "character_version" => Access::Text(
        |card| &card.character_version,
        |card| &mut card.character_version,
    ),
    "tags" => Access::List(|card| &card.tags, |card| &mut card.tags),
    "talkativeness" => Access::Fraction(
        |card| &card.extensions.talkativeness,
        |card| &mut card.extensions.talkativeness,
    ),
    "favorite" | "fav" => Access::Flag(|card| &card.extensions.fav, |card| &mut card.extensions.fav),
    "world" => Access::Text(
        |card| &card.extensions.world,
        |card| &mut card.extensions.world,
    ),
    "depthPrompt" | "depth_prompt_prompt" => Access::Text(
        |card| &card.extensions.depth_prompt.prompt,
        |card| &mut card.extensions.depth_prompt.prompt,
    ),
    "depthPromptDepth" | "depth_prompt_depth" => Access::Whole(
        |card| &card.extensions.depth_prompt.depth,
        |card| &mut card.extensions.depth_prompt.depth,
    ),
    "depthPromptRole" | "depth_prompt_role" => Access::Text(
        |card| &card.extensions.depth_prompt.role,
        |card| &mut card.extensions.depth_prompt.role,
    ),
}
