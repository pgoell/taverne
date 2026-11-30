//! What the assistant proposes, and writing the part of it the user keeps.

use axum::extract::State;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

use super::characters;
use crate::api::error::{Error, Failure, Json};
use crate::api::state::Shared;

/// What a proposal changes. Each area of the app the assistant writes is one
/// variant.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(tag = "area", rename_all = "snake_case")]
#[schema(as = assistant::Target)]
pub enum Target {
    /// A character's card, or a new character when `card` is left out.
    Character {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        card: Option<String>,
    },
}

/// One field a proposal changes: what it held when the assistant proposed the
/// change, and what it would hold.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[schema(as = assistant::Field)]
pub struct Field {
    pub key: String,
    #[schema(value_type = Value)]
    pub before: Value,
    #[schema(value_type = Value)]
    pub after: Value,
}

/// A `proposal` event: a change the assistant asks the user to look at.
/// Nothing is written until the user applies it.
#[derive(Clone, Debug, Serialize, ToSchema)]
#[schema(as = assistant::Proposal)]
pub struct Proposal {
    /// The call that made it, unique within one answer.
    pub id: String,
    pub target: Target,
    /// What the change is made to, such as the character's name.
    pub title: String,
    /// What the change does, in the assistant's words.
    pub summary: String,
    pub fields: Vec<Field>,
}

/// The part of a proposal the user keeps.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = assistant::Chosen)]
#[serde(deny_unknown_fields)]
pub struct Chosen {
    pub target: Target,
    /// The fields to write, each with the `before` the proposal carried.
    pub fields: Vec<Field>,
}

/// What applying wrote.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = assistant::Applied)]
pub struct Applied {
    /// What was written, such as the card id of the character, new or not.
    pub target: String,
}

/// Writes the fields of a proposal the user chose.
///
/// Each field must still hold the `before` it carries; one that changed since
/// refuses the whole change with 409, so a proposal never undoes an edit made
/// after it. A proposal of a new character makes one.
#[utoipa::path(
    post,
    path = "/assistant/apply",
    operation_id = "applyAssistantChange",
    tag = "assistant",
    request_body = Chosen,
    responses(
        (status = OK, description = "What was written.", body = Applied),
        (status = BAD_REQUEST, description = "A field the area does not have.", body = Failure),
        (status = NOT_FOUND, description = "What the change is made to is gone.", body = Failure),
        (status = CONFLICT, description = "A field changed since the proposal.", body = Failure),
    ),
)]
pub(super) async fn apply(
    State(shared): State<Shared>,
    Json(chosen): Json<Chosen>,
) -> Result<axum::Json<Applied>, Error> {
    let applied = match &chosen.target {
        Target::Character { card } => characters::apply(&shared, card.as_deref(), &chosen.fields)?,
    };
    Ok(axum::Json(applied))
}
