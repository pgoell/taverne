//! The personas the user writes as, read and proposed. A new persona needs
//! a picture, so the assistant changes the ones there are.

use serde_json::{Map, Value, json};

use super::super::change::{Applied, Field, Target};
use super::super::fields::{self, Spec, text, whole};
use super::super::tools::{Ran, Refusal, tool};
use crate::api::error::{Code, Error};
use crate::api::state::Shared;
use crate::provider::backend::Tool;
use crate::store::settings::file::Settings;
use crate::store::settings::personas::{self, Persona, Position, Role};

const POSITIONS: &[i64] = &[0, 1, 2, 3, 4, 9];
const ROLES: &[i64] = &[0, 1, 2];

const SPEC: Spec = &[
    text("name").description("The user's name under this persona."),
    text("title").description("Short label shown in the persona list."),
    text("description").description("Persona description injected into the prompt."),
    whole("position")
        .default_whole(0)
        .allowed(POSITIONS)
        .description(
            "0 in prompt, 1 after char, 2 top of AN, 3 bottom of AN, 4 at depth, 9 nowhere.",
        ),
    whole("depth")
        .default_whole(2)
        .description("Chat depth when position is 4."),
    whole("role")
        .default_whole(0)
        .allowed(ROLES)
        .description("0 system, 1 user, 2 assistant."),
    text("lorebook").description("Lorebook name attached to this persona."),
];

pub(in super::super) fn tools() -> Vec<Tool> {
    vec![
        tool(
            "list_personas",
            "Lists the user's personas: each one's avatar id and the fields the assistant can change. position: 0 in the prompt, 1 after the character, 2 top of the author's note, 3 bottom of it, 4 at `depth` in the chat, 9 nowhere. role: 0 system, 1 user, 2 assistant.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "propose_persona",
            "Proposes changes to one of the user's personas. Nothing is saved until the user applies it.",
            json!({
                "type": "object",
                "properties": {
                    "avatar": {"type": "string"},
                    "summary": {"type": "string", "description": "One sentence on what the proposal does."},
                    "fields": fields::properties(SPEC),
                },
                "required": ["avatar", "summary", "fields"],
            }),
        ),
    ]
}

pub(in super::super) fn run(
    shared: &Shared,
    name: &str,
    arguments: &Value,
) -> Option<Result<Ran, Refusal>> {
    let ran = match name {
        "list_personas" => list(shared),
        "propose_persona" => propose(shared, arguments),
        _ => return None,
    };
    Some(ran)
}

fn fields_of(persona: &Persona) -> Map<String, Value> {
    let held = json!({
        "name": persona.name,
        "title": persona.title,
        "description": persona.description,
        "position": persona.position.number(),
        "depth": persona.depth,
        "role": persona.role.number(),
        "lorebook": persona.lorebook,
    });
    fields::view(SPEC, held.as_object().unwrap_or(&Map::new()))
}

fn list(shared: &Shared) -> Result<Ran, Refusal> {
    let found: Vec<Value> = personas::all(&shared.settings()?)
        .iter()
        .map(|persona| {
            let mut shown = fields_of(persona);
            shown.insert("avatar".to_owned(), json!(persona.avatar));
            Value::Object(shown)
        })
        .collect();
    let shown = format!("Listed {} personas", found.len());
    Ok(Ran::read(json!(found), shown))
}

fn propose(shared: &Shared, arguments: &Value) -> Result<Ran, Refusal> {
    let (summary, given) = super::proposal_of(arguments)?;
    let avatar = super::text(arguments, "avatar")?;
    if let Some(name) = given.get("name").and_then(Value::as_str)
        && name.trim().is_empty()
    {
        return Err(Refusal::from("a persona's `name` cannot be empty"));
    }
    let persona = personas::by_avatar(&shared.settings()?, &avatar)
        .ok_or_else(|| Refusal(format!("there is no persona {avatar:?}")))?;
    let fields = fields::proposed(SPEC, Some(&fields_of(&persona)), given)?;
    Ok(Ran::proposed(
        Target::Persona { avatar },
        persona.name,
        summary,
        fields,
    ))
}

pub(in super::super) fn apply(
    shared: &Shared,
    avatar: &str,
    fields: &[Field],
) -> Result<Applied, Error> {
    Settings::change::<_, Error>(shared.data(), |settings| {
        let mut persona = personas::by_avatar(settings, avatar)
            .ok_or_else(|| Error::new(Code::NotFound, "the persona is gone"))?;
        let afters = fields::chosen(SPEC, Some(&fields_of(&persona)), fields)?;
        super::require_text(&afters, "name", false, "a persona's `name` cannot be empty")?;
        let text = |key: &str| afters.get(key).and_then(Value::as_str).map(str::to_owned);
        let whole = |key: &str| afters.get(key).and_then(Value::as_i64);
        if let Some(name) = text("name") {
            persona.name = name;
        }
        if let Some(title) = text("title") {
            persona.title = title;
        }
        if let Some(description) = text("description") {
            persona.description = description;
        }
        if let Some(lorebook) = text("lorebook") {
            persona.lorebook = lorebook;
        }
        if let Some(position) = whole("position") {
            persona.position = Position::of(position);
        }
        if let Some(depth) = whole("depth") {
            persona.depth = depth;
        }
        if let Some(role) = whole("role") {
            persona.role = Role::of(role);
        }
        personas::save(settings, &persona);
        Ok(Applied {
            target: avatar.to_owned(),
        })
    })
}
