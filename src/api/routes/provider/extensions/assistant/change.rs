//! What the assistant proposes, and writing the part of it the user keeps.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use axum::extract::State;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

use super::areas::{characters, personas, prompts, quick_replies, regex, worlds};
use crate::api::error::{Code, Error, Failure, Json};
use crate::api::state::Shared;
use crate::store::data_dir::safe_name;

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
    /// An entry of a lorebook, or a new entry when `uid` is left out.
    LorebookEntry {
        lorebook: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        uid: Option<i64>,
    },
    /// A prompt of a chat completion preset, or a new prompt when
    /// `identifier` is left out.
    Prompt {
        preset: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        identifier: Option<String>,
    },
    /// The samplers and lengths of a chat completion preset.
    Preset { preset: String },
    /// A global regex script, or a new one when `id` is left out.
    Regex {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
    },
    /// A reply of a quick reply set, or a new reply when `id` is left out.
    QuickReply {
        set: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<i64>,
    },
    /// One of the user's personas.
    Persona { avatar: String },
}

impl Target {
    /// Key identifying the underlying file (using `safe_name`) so concurrent
    /// applies targeting the same sanitized file serialize instead of losing updates.
    fn lock_key(&self, root: &std::path::Path) -> String {
        let prefix = root.display();
        let norm = |raw: &str| safe_name(raw).unwrap_or_else(|| raw.to_owned());
        match self {
            Self::Character { card } => {
                format!(
                    "{prefix}:character:{}",
                    card.as_deref().map_or_else(|| "_new".to_owned(), norm)
                )
            }
            Self::LorebookEntry { lorebook, .. } => format!("{prefix}:world:{}", norm(lorebook)),
            Self::Prompt { preset, .. } | Self::Preset { preset } => {
                format!("{prefix}:preset:{}", norm(preset))
            }
            Self::QuickReply { set, .. } => format!("{prefix}:quick_reply:{}", norm(set)),
            Self::Regex { .. } | Self::Persona { .. } => format!("{prefix}:settings"),
        }
    }
}

fn target_lock(key: &str) -> Arc<Mutex<()>> {
    static LOCKS: LazyLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = LazyLock::new(Mutex::default);
    let mut locks = LOCKS.lock().unwrap_or_else(PoisonError::into_inner);
    Arc::clone(locks.entry(key.to_owned()).or_default())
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
    /// Unique to this proposal, so that the page can tell every proposal of a
    /// conversation apart: providers repeat tool-call ids across answers.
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
/// after it. A proposal of something new, such as a character or a lorebook entry, makes it.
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
    let applied = tokio::task::spawn_blocking(move || apply_locked(&shared, &chosen))
        .await
        .map_err(|_| Error::new(Code::Internal, "the server failed to apply the change"))??;
    Ok(axum::Json(applied))
}

fn apply_locked(shared: &Shared, chosen: &Chosen) -> Result<Applied, Error> {
    let key = chosen.target.lock_key(shared.data().user());
    let lock = target_lock(&key);
    let _held = lock.lock().unwrap_or_else(PoisonError::into_inner);
    match &chosen.target {
        Target::Character { card } => characters::apply(shared, card.as_deref(), &chosen.fields),
        Target::LorebookEntry { lorebook, uid } => {
            worlds::apply(shared, lorebook, *uid, &chosen.fields)
        }
        Target::Prompt { preset, identifier } => {
            prompts::apply_prompt(shared, preset, identifier.as_deref(), &chosen.fields)
        }
        Target::Preset { preset } => prompts::apply_samplers(shared, preset, &chosen.fields),
        Target::Regex { id } => regex::apply(shared, id.as_deref(), &chosen.fields),
        Target::QuickReply { set, id } => quick_replies::apply(shared, set, *id, &chosen.fields),
        Target::Persona { avatar } => personas::apply(shared, avatar, &chosen.fields),
    }
}
