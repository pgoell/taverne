//! The persona fields the persona commands read and write, as one table.
//!
//! As with the cards, SillyTavern names a field twice: `/persona-update` takes
//! `descriptionPosition` while `/persona-get field=` takes the settings' own
//! `position` (`getPersonaFieldArgs` and `getPersonaDataCallback` of
//! `public/scripts/personas.js`).

use serde_json::Value;

use crate::store::settings::personas::{Persona, Position, Role};

/// The names `parsePersonaPosition` takes for a place, `POSITION_NAME_MAP`.
const PLACES: [(&str, i64); 5] = [
    ("inprompt", 0),
    ("topan", 2),
    ("bottoman", 3),
    ("atdepth", 4),
    ("none", 9),
];

/// The names `parsePersonaRole` takes for a role, `ROLE_NAME_MAP`.
const ROLES: [(&str, i64); 3] = [("system", 0), ("user", 1), ("assistant", 2)];

/// How the text a script writes becomes a persona value, and back.
enum Access {
    /// Text, as it stands.
    Text(fn(&Persona) -> &String, fn(&mut Persona) -> &mut String),
    /// Where the description goes, by `POSITION_NAME_MAP`'s name or its
    /// number. Anything else leaves the field as it was, as
    /// `parsePersonaPosition` answering null does.
    Place,
    /// Who the description comes from, by `ROLE_NAME_MAP`'s name or its
    /// number.
    Role,
    /// How deep the description goes, a whole number.
    Depth,
}

/// One field of a persona: what the commands call it, and how it is read and
/// written.
pub(super) struct Field {
    /// The name `/persona-create` and `/persona-update` take it under.
    pub(super) arg: &'static str,
    /// The name the settings hold it under, which `/persona-get field=` takes.
    pub(super) key: &'static str,
    access: Access,
}

impl Field {
    /// The field's value, as JSON.
    pub(super) fn read(&self, persona: &Persona) -> Value {
        match self.access {
            Access::Text(read, _) => Value::from(read(persona).as_str()),
            Access::Place => Value::from(persona.position.number()),
            Access::Role => Value::from(persona.role.number()),
            Access::Depth => Value::from(persona.depth),
        }
    }

    /// Writes `value` into the persona, reading it as the field's own type.
    pub(super) fn write(&self, persona: &mut Persona, value: &str) {
        match self.access {
            Access::Text(_, write) => *write(persona) = value.to_owned(),
            Access::Place => {
                if let Some(number) = named(value, &PLACES, &[0, 1, 2, 3, 4, 9]) {
                    persona.position = Position::of(number);
                }
            }
            Access::Role => {
                if let Some(number) = named(value, &ROLES, &[0, 1, 2]) {
                    persona.role = Role::of(number);
                }
            }
            Access::Depth => {
                if let Ok(found) = value.trim().parse() {
                    persona.depth = found;
                }
            }
        }
    }
}

/// The field `name` names, by either of its two names.
pub(super) fn field(name: &str) -> Option<&'static Field> {
    FIELDS
        .iter()
        .find(|field| field.arg == name || field.key == name)
}

/// Every field a script can write.
pub(super) const FIELDS: &[Field] = &[
    Field {
        arg: "name",
        key: "name",
        access: Access::Text(|persona| &persona.name, |persona| &mut persona.name),
    },
    Field {
        arg: "description",
        key: "description",
        access: Access::Text(
            |persona| &persona.description,
            |persona| &mut persona.description,
        ),
    },
    Field {
        arg: "title",
        key: "title",
        access: Access::Text(|persona| &persona.title, |persona| &mut persona.title),
    },
    Field {
        arg: "descriptionPosition",
        key: "position",
        access: Access::Place,
    },
    Field {
        arg: "descriptionDepth",
        key: "depth",
        access: Access::Depth,
    },
    Field {
        arg: "descriptionRole",
        key: "role",
        access: Access::Role,
    },
    Field {
        arg: "lorebook",
        key: "lorebook",
        access: Access::Text(|persona| &persona.lorebook, |persona| &mut persona.lorebook),
    },
];

/// The number a value stands for: one of `names`, without regard to case,
/// else a number `allowed` holds.
fn named(value: &str, names: &[(&str, i64)], allowed: &[i64]) -> Option<i64> {
    let text = value.trim().to_lowercase();
    if let Some((_, number)) = names.iter().find(|(name, _)| *name == text) {
        return Some(*number);
    }
    let number = text.parse().ok()?;
    allowed.contains(&number).then_some(number)
}

/// The file name a new persona takes, `${Date.now()}-${name without
/// punctuation}.png`.
pub(super) fn fresh_avatar(name: &str, now: i64) -> String {
    let letters: String = name
        .chars()
        .filter(|char| char.is_ascii_alphanumeric())
        .collect();
    format!("{now}-{letters}.png")
}
