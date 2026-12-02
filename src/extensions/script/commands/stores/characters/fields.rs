//! The card fields the character commands read and write, as one table.
//!
//! SillyTavern names the same field twice: `/char-create` and `/char-update`
//! take `firstMessage` while `/char-get field=` takes the card's own
//! `first_mes` (`getCharacterFieldArgs` and `getCharacterDataCallback` of
//! `public/scripts/slash-commands.js`). One row carries both names and the
//! field's type, so a field is added in one place and the three commands
//! follow.

use serde_json::Value;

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

/// Every field, in the order `/char-get` writes them into its JSON.
pub(super) const FIELDS: &[Field] = &[
    Field {
        arg: "name",
        key: "name",
        access: Access::Text(|card| &card.name, |card| &mut card.name),
    },
    Field {
        arg: "description",
        key: "description",
        access: Access::Text(|card| &card.description, |card| &mut card.description),
    },
    Field {
        arg: "personality",
        key: "personality",
        access: Access::Text(|card| &card.personality, |card| &mut card.personality),
    },
    Field {
        arg: "scenario",
        key: "scenario",
        access: Access::Text(|card| &card.scenario, |card| &mut card.scenario),
    },
    Field {
        arg: "firstMessage",
        key: "first_mes",
        access: Access::Text(|card| &card.first_mes, |card| &mut card.first_mes),
    },
    Field {
        arg: "messageExamples",
        key: "mes_example",
        access: Access::Text(|card| &card.mes_example, |card| &mut card.mes_example),
    },
    Field {
        arg: "creatorNotes",
        key: "creator_notes",
        access: Access::Text(|card| &card.creator_notes, |card| &mut card.creator_notes),
    },
    Field {
        arg: "systemPrompt",
        key: "system_prompt",
        access: Access::Text(|card| &card.system_prompt, |card| &mut card.system_prompt),
    },
    Field {
        arg: "postHistoryInstructions",
        key: "post_history_instructions",
        access: Access::Text(
            |card| &card.post_history_instructions,
            |card| &mut card.post_history_instructions,
        ),
    },
    Field {
        arg: "creator",
        key: "creator",
        access: Access::Text(|card| &card.creator, |card| &mut card.creator),
    },
    Field {
        arg: "characterVersion",
        key: "character_version",
        access: Access::Text(
            |card| &card.character_version,
            |card| &mut card.character_version,
        ),
    },
    Field {
        arg: "tags",
        key: "tags",
        access: Access::List(|card| &card.tags, |card| &mut card.tags),
    },
    Field {
        arg: "talkativeness",
        key: "talkativeness",
        access: Access::Fraction(
            |card| &card.extensions.talkativeness,
            |card| &mut card.extensions.talkativeness,
        ),
    },
    Field {
        arg: "favorite",
        key: "fav",
        access: Access::Flag(|card| &card.extensions.fav, |card| &mut card.extensions.fav),
    },
    Field {
        arg: "world",
        key: "world",
        access: Access::Text(
            |card| &card.extensions.world,
            |card| &mut card.extensions.world,
        ),
    },
    Field {
        arg: "depthPrompt",
        key: "depth_prompt_prompt",
        access: Access::Text(
            |card| &card.extensions.depth_prompt.prompt,
            |card| &mut card.extensions.depth_prompt.prompt,
        ),
    },
    Field {
        arg: "depthPromptDepth",
        key: "depth_prompt_depth",
        access: Access::Whole(
            |card| &card.extensions.depth_prompt.depth,
            |card| &mut card.extensions.depth_prompt.depth,
        ),
    },
    Field {
        arg: "depthPromptRole",
        key: "depth_prompt_role",
        access: Access::Text(
            |card| &card.extensions.depth_prompt.role,
            |card| &mut card.extensions.depth_prompt.role,
        ),
    },
];
