use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::{GROUP, forget_tags};
use crate::api::error::{Code, Error, Failure, Json};
use crate::api::routes::chats::answer::Rendered;
use crate::api::routes::chats::now;
use crate::api::state::Shared;
use crate::store::characters::Characters;
use crate::store::chats::{Activation, Generation, Group, Groups, NewGroup};

/// A group as its file holds it: every key of `groups/<id>.json`, which
/// SillyTavern's own keys and another tool's alike reach the client
/// unchanged. A list adds the `date_added`, `create_date`, `date_last_chat`
/// and `chat_size` that `/api/groups/all` works out from the files
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/groups.js>).
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = groups::Group, value_type = Object)]
pub struct Shown(Map<String, Value>);

impl Shown {
    pub(super) fn of(group: Group) -> Self {
        Self(group.into_fields())
    }
}

/// How a group picks who speaks next, `group_activation_strategy` in
/// SillyTavern's `public/scripts/group-chats.js`.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = groups::Strategy)]
pub enum Strategy {
    /// The members the last message names, then each by talkativeness.
    #[default]
    Natural,
    /// Every member in the order of the list.
    List,
    /// Only the member the user picks.
    Manual,
    /// One member who has not spoken since the user last did.
    Pooled,
}

impl From<Strategy> for Activation {
    fn from(strategy: Strategy) -> Self {
        match strategy {
            Strategy::Natural => Self::Natural,
            Strategy::List => Self::List,
            Strategy::Manual => Self::Manual,
            Strategy::Pooled => Self::Pooled,
        }
    }
}

/// How a group builds the prompt from its members' cards,
/// `group_generation_mode` in SillyTavern's `public/scripts/group-chats.js`.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = groups::Mode)]
pub enum Mode {
    /// The speaking member's card alone.
    #[default]
    Swap,
    /// Every member's card, one after the other.
    Append,
    /// Every member's card, muted members' included.
    AppendDisabled,
}

impl From<Mode> for Generation {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Swap => Self::Swap,
            Mode::Append => Self::Append,
            Mode::AppendDisabled => Self::AppendDisabled,
        }
    }
}

/// What a new group is made with. Every field left out takes the default
/// SillyTavern's `/api/groups/create` gives it, and the new group opens on a
/// chat named after its id.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
#[schema(as = groups::Created)]
pub struct Created {
    /// `New Group` when left out.
    pub name: Option<String>,
    /// The card files of the members, `Ada.png` and so on.
    pub members: Vec<String>,
    /// The group's own picture, left out of the file when there is none.
    pub avatar_url: Option<String>,
    /// Whether a member may answer their own message.
    pub allow_self_responses: bool,
    pub activation_strategy: Strategy,
    pub generation_mode: Mode,
    /// The muted members, by card file.
    pub disabled_members: Vec<String>,
    /// Left out of the file when there is none.
    pub fav: Option<bool>,
    /// Seconds between turns in auto mode; 5 when left out.
    pub auto_mode_delay: Option<u64>,
    pub generation_mode_join_prefix: String,
    pub generation_mode_join_suffix: String,
}

impl Created {
    fn into_new(self) -> NewGroup {
        let given = NewGroup::default();
        NewGroup {
            name: self.name,
            members: self.members,
            avatar_url: self.avatar_url,
            allow_self_responses: self.allow_self_responses,
            activation: self.activation_strategy.into(),
            generation: self.generation_mode.into(),
            disabled_members: self.disabled_members,
            fav: self.fav,
            auto_mode_delay: self.auto_mode_delay.unwrap_or(given.auto_mode_delay),
            generation_mode_join_prefix: self.generation_mode_join_prefix,
            generation_mode_join_suffix: self.generation_mode_join_suffix,
            ..given
        }
    }
}

/// A whole group to write, as SillyTavern's `/api/groups/edit` takes it: the
/// object replaces the file, so a key left out is a key dropped.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = groups::Edited, value_type = Object)]
pub struct Edited(Map<String, Value>);

fn groups(shared: &Shared) -> Groups {
    Groups::new(shared.data().clone())
}

/// Every group, sorted by file name, with when it was made and what its chats
/// add up to.
#[utoipa::path(
    get,
    path = "/groups",
    tag = "groups",
    operation_id = "listGroups",
    responses((status = OK, description = "The groups.", body = [Shown])),
)]
async fn list(State(shared): State<Shared>) -> Result<Rendered<Vec<Shown>>, Error> {
    let store = groups(&shared);
    let found = tokio::task::spawn_blocking(move || store.list()).await??;
    Ok(Rendered(
        StatusCode::OK,
        found.into_iter().map(Shown::of).collect(),
    ))
}

/// Makes a group.
///
/// Its id is the moment it was made, as SillyTavern names one, and it opens
/// on a chat of that name whose file the first save writes.
#[utoipa::path(
    post,
    path = "/groups",
    tag = "groups",
    operation_id = "createGroup",
    request_body = Created,
    responses(
        (status = CREATED, description = "The group.", body = Shown),
        (status = BAD_REQUEST, description = "The body is not a group to make.", body = Failure),
    ),
)]
async fn create(
    State(shared): State<Shared>,
    Json(created): Json<Created>,
) -> Result<Rendered<Shown>, Error> {
    let made = groups(&shared).create(created.into_new(), now())?;
    Ok(Rendered(StatusCode::CREATED, Shown::of(made)))
}

/// One group, as its file holds it.
#[utoipa::path(
    get,
    path = "/groups/{group}",
    tag = "groups",
    operation_id = "getGroup",
    params(("group" = String, Path, description = GROUP)),
    responses(
        (status = OK, description = "The group.", body = Shown),
        (status = NOT_FOUND, description = "No such group.", body = Failure),
    ),
)]
async fn read(
    State(shared): State<Shared>,
    Path(group): Path<String>,
) -> Result<Rendered<Shown>, Error> {
    Ok(Rendered(
        StatusCode::OK,
        Shown::of(groups(&shared).get(&group)?),
    ))
}

/// Writes a whole group over the one that is there.
///
/// The body is the object SillyTavern's `/api/groups/edit` takes, and its `id`
/// is the one in the path, so a group cannot be written over another's file.
#[utoipa::path(
    put,
    path = "/groups/{group}",
    tag = "groups",
    operation_id = "saveGroup",
    params(("group" = String, Path, description = GROUP)),
    request_body = Edited,
    responses(
        (status = OK, description = "The group as it was written.", body = Shown),
        (status = BAD_REQUEST, description = "The body names no id, or another group's.", body = Failure),
        (status = NOT_FOUND, description = "No such group.", body = Failure),
    ),
)]
async fn edit(
    State(shared): State<Shared>,
    Path(group): Path<String>,
    Json(Edited(fields)): Json<Edited>,
) -> Result<Rendered<Shown>, Error> {
    let store = groups(&shared);
    store.get(&group)?;
    let held = Group::from_fields(fields)
        .ok_or_else(|| Error::new(Code::BadRequest, "the group names no id"))?;
    if held.id() != group {
        return Err(Error::new(
            Code::BadRequest,
            "the group's id is not the one in the path",
        ));
    }
    store.save(&held)?;
    Ok(Rendered(StatusCode::OK, Shown::of(held)))
}

/// Deletes a group, every chat it names, and its tags.
#[utoipa::path(
    delete,
    path = "/groups/{group}",
    tag = "groups",
    operation_id = "deleteGroup",
    params(("group" = String, Path, description = GROUP)),
    responses(
        (status = NO_CONTENT, description = "The group is gone."),
        (status = NOT_FOUND, description = "No such group.", body = Failure),
    ),
)]
async fn delete(
    State(shared): State<Shared>,
    Path(group): Path<String>,
) -> Result<StatusCode, Error> {
    groups(&shared).delete(&group)?;
    forget_tags(&shared, &group)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Turns a character's chat into a group chat.
///
/// A new group named `Group: <character>` holds that character alone and a
/// copy of the chat, as SillyTavern's `convertSoloToGroupChat` makes one. The
/// character's own chat stays as it is.
#[utoipa::path(
    post,
    path = "/characters/{card}/chats/{chat}/group",
    tag = "groups",
    operation_id = "convertChatToGroup",
    params(
        ("card" = String, Path, description = "The card's file name without `.png`."),
        ("chat" = String, Path, description = super::CHAT),
    ),
    responses(
        (status = CREATED, description = "The new group.", body = Shown),
        (status = NOT_FOUND, description = "No such card, or no such chat.", body = Failure),
    ),
)]
async fn convert(
    State(shared): State<Shared>,
    Path((card, chat)): Path<(String, String)>,
) -> Result<Rendered<Shown>, Error> {
    let found = Characters::new(shared.data().clone()).read(&card)?;
    let made = groups(&shared).convert(shared.chats(), &found, &chat, now())?;
    Ok(Rendered(StatusCode::CREATED, Shown::of(made)))
}

/// The routes over the groups themselves.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(list, create))
        .routes(routes!(read, edit, delete))
        .routes(routes!(convert))
}
