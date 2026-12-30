use std::collections::HashMap;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::{CHAT, GROUP, holding};
use crate::api::error::{Code, Error, Failure, Json};
use crate::api::routes::chats::answer::{Asked, Rendered};
use crate::api::routes::chats::files::{Named, Page, Paging, Summary, paged};
use crate::api::routes::chats::messages::Changed;
use crate::api::routes::chats::messages::filling::{Filling, Place};
use crate::api::routes::chats::metadata::{Linked, Noted, linked_world, note_of, noted};
use crate::api::routes::chats::now;
use crate::api::state::Shared;
use crate::extensions::script::quick_replies::triggers;
use crate::format::card::Card;
use crate::format::chat::{Chat, NewMessage, Speaker, Timestamp};
use crate::store::characters::Characters;
use crate::store::chats::{Folder, Group, Groups, Overwrite};
use crate::store::settings::file::Settings;
use crate::store::settings::secrets;

/// One chat of a group.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = groups::Chat)]
pub struct Listed {
    /// The file name without `.jsonl`, which every other route names the chat
    /// by.
    pub name: String,
    /// Whether the group is on this chat.
    pub current: bool,
    /// What the file holds, or nothing for a chat the group names whose file
    /// no save has written yet.
    pub summary: Option<Summary>,
}

/// A new name for a group's chat.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = groups::NewName)]
pub struct NewName {
    pub name: String,
}

/// The greeting a member opens a group chat with, as
/// `getFirstCharacterMessage` picks one: at random among the card's first
/// message and its alternate greetings, leaving out the ones that hold
/// nothing, trimmed, with its macros resolved for that member
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/group-chats.js#L578>).
/// `None` when the card offers no greeting with anything in it.
fn greeting(card: &Card, filling: &mut Filling) -> Option<String> {
    let found: Vec<&str> = std::iter::once(card.first_mes.as_str())
        .chain(card.alternate_greetings.iter().map(String::as_str))
        .filter(|text| !text.is_empty())
        .collect();
    let picked = found.get(roll(found.len()))?.trim();
    (!picked.is_empty()).then(|| filling.fill(picked))
}

/// A number below `count`, which is `0` for no count at all.
fn roll(count: usize) -> usize {
    let Ok(count) = u64::try_from(count) else {
        return 0;
    };
    if count == 0 {
        return 0;
    }
    let mut bytes = [0u8; 8];
    getrandom::getrandom(&mut bytes).expect("the system has a random source");
    usize::try_from(u64::from_le_bytes(bytes) % count).unwrap_or(0)
}

/// The chat a group is started with, as SillyTavern's `getGroupChat` writes a
/// fresh one
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/group-chats.js#L255>):
/// the header a group chat carries, then one greeting per member, each
/// showing that member's name and picture. A member whose card is not there,
/// or whose greetings hold nothing, speaks no message.
fn opening(
    characters: &Characters,
    settings: &Settings,
    group: &Group,
    chat_id: &str,
    now: Timestamp,
) -> Chat {
    let header = json!({
        "chat_metadata": {"integrity": secrets::id()},
        "user_name": "unused",
        "character_name": "unused",
    });
    let mut fresh = Chat::from_lines(vec![header]);
    for member in group.members() {
        let stem = member.strip_suffix(".png").unwrap_or(member);
        let Ok(found) = characters.read(stem) else {
            continue;
        };
        let mut filling = Filling::of_speaker(
            settings,
            characters,
            Place::Group(group),
            Some(member),
            &fresh,
            chat_id,
        );
        let Some(text) = greeting(&found.card, &mut filling) else {
            continue;
        };
        filling.keep(&mut fresh);
        let mut message = NewMessage::new(
            Speaker::Character(found.card.chat_name().to_owned()),
            text,
            now,
        );
        message.avatar = Some((*member).to_owned());
        fresh.append(message);
    }
    fresh
}

fn groups(shared: &Shared) -> Groups {
    Groups::new(shared.data().clone())
}

/// The group's chats, in the order the group names them.
#[utoipa::path(
    get,
    path = "/groups/{group}/chats",
    tag = "groups",
    operation_id = "listGroupChats",
    params(("group" = String, Path, description = GROUP)),
    responses(
        (status = OK, description = "The chats.", body = [Listed]),
        (status = NOT_FOUND, description = "No such group.", body = Failure),
    ),
)]
async fn list(
    State(shared): State<Shared>,
    Path(group): Path<String>,
) -> Result<Rendered<Vec<Listed>>, Error> {
    let listed = tokio::task::spawn_blocking(move || -> Result<Vec<Listed>, Error> {
        let held = groups(&shared).get(&group)?;
        let mut found: HashMap<String, Summary> = shared
            .index()?
            .group_chats(&held)?
            .into_iter()
            .map(|info| (info.file_id.clone(), Summary::from(info)))
            .collect();
        Ok(held
            .chats()
            .into_iter()
            .map(|name| Listed {
                current: held.chat_id() == name,
                summary: found.remove(name),
                name: name.to_owned(),
            })
            .collect())
    })
    .await
    .map_err(|_| Error::new(Code::Internal, "the server failed to list group chats"))??;
    Ok(Rendered(StatusCode::OK, listed))
}

/// Starts a chat in the group, on one greeting per member.
///
/// The chat is named for the moment it was started, becomes the one the group
/// is on, and is written at once, so that it has a revision to change it
/// against. Each member's greeting has its macros resolved for that member.
#[utoipa::path(
    post,
    path = "/groups/{group}/chats",
    tag = "groups",
    operation_id = "startGroupChat",
    params(("group" = String, Path, description = GROUP)),
    responses(
        (status = CREATED, description = "The chat is started.", body = Named),
        (status = NOT_FOUND, description = "No such group.", body = Failure),
    ),
)]
async fn create(
    State(shared): State<Shared>,
    Path(group): Path<String>,
) -> Result<Rendered<Named>, Error> {
    let store = groups(&shared);
    let held = store.get(&group)?;
    let now = now();
    let name = store.start_chat(&group, now)?;
    let fresh = opening(
        &Characters::new(shared.data().clone()),
        &shared.settings()?,
        &held,
        &name,
        now,
    );
    shared
        .chats()
        .save(Folder::Group, &name, &fresh, Overwrite::Forced, now)?;
    let mut revision = shared.chats().open(Folder::Group, &name)?.revision;
    triggers::new_chat(&shared, None, &name, &mut revision).await;
    Ok(Rendered(
        StatusCode::CREATED,
        Named {
            name,
            revision: revision.to_string(),
        },
    ))
}

/// One page of a group's chat, the newest messages when no page is named.
///
/// The first message shows with its macros resolved for the member who sent
/// it, also where the file still holds them.
#[utoipa::path(
    get,
    path = "/groups/{group}/chats/{chat}",
    tag = "groups",
    operation_id = "readGroupChat",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT), Paging),
    responses(
        (status = OK, description = "The page.", body = Page),
        (status = NOT_FOUND, description = "No such group, or no such chat of it.", body = Failure),
    ),
)]
async fn read(
    State(shared): State<Shared>,
    Path((group, chat)): Path<(String, String)>,
    Asked(paging): Asked<Paging>,
) -> Result<Rendered<Page>, Error> {
    let page = tokio::task::spawn_blocking(move || -> Result<Page, Error> {
        let held = holding(&shared, &group, &chat)?;
        let mut opened = shared.chats().open(Folder::Group, &chat)?;
        Filling::of_message(
            &shared.settings()?,
            &Characters::new(shared.data().clone()),
            Place::Group(&held),
            &opened.chat,
            &chat,
            0,
        )
        .fill_greeting(&mut opened.chat);
        let note = note_of(&shared, &opened)?;
        Ok(paged(&opened, &paging, note))
    })
    .await
    .map_err(|_| Error::new(Code::Internal, "the server failed to read a group chat"))??;
    Ok(Rendered(StatusCode::OK, page))
}

/// Sets the author's note of one group chat.
///
/// Writes the same five `chat_metadata` keys the character route writes, so
/// SillyTavern reads the same note back.
#[utoipa::path(
    put,
    path = "/groups/{group}/chats/{chat}/note",
    tag = "groups",
    operation_id = "setGroupChatNote",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT)),
    request_body = Noted,
    responses(
        (status = OK, description = "The chat's revision after the change.", body = Changed),
        (status = NOT_FOUND, description = "No such group, or no such chat of it.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn set_note(
    State(shared): State<Shared>,
    Path((group, chat)): Path<(String, String)>,
    Json(sent): Json<Noted>,
) -> Result<Rendered<Changed>, Error> {
    holding(&shared, &group, &chat)?;
    noted(&shared, Folder::Group, &chat, sent)
}

/// Puts the group on one of its chats.
#[utoipa::path(
    put,
    path = "/groups/{group}/chats/{chat}/current",
    tag = "groups",
    operation_id = "openGroupChat",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT)),
    responses(
        (status = NO_CONTENT, description = "The group is on that chat."),
        (status = NOT_FOUND, description = "No such group, or no such chat of it.", body = Failure),
    ),
)]
async fn open(
    State(shared): State<Shared>,
    Path((group, chat)): Path<(String, String)>,
) -> Result<StatusCode, Error> {
    groups(&shared).open_chat(&group, &chat, now())?;
    Ok(StatusCode::NO_CONTENT)
}

/// Renames a group's chat.
///
/// The new name goes last in the group's chats, and a group that was on that
/// chat follows it.
#[utoipa::path(
    put,
    path = "/groups/{group}/chats/{chat}/name",
    tag = "groups",
    operation_id = "renameGroupChat",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT)),
    request_body = NewName,
    responses(
        (status = OK, description = "The chat's new name, and its revision.", body = Named),
        (status = BAD_REQUEST, description = "The name is taken.", body = Failure),
        (status = NOT_FOUND, description = "No such group, or no such chat of it.", body = Failure),
    ),
)]
async fn rename(
    State(shared): State<Shared>,
    Path((group, chat)): Path<(String, String)>,
    Json(sent): Json<NewName>,
) -> Result<Rendered<Named>, Error> {
    let name = groups(&shared).rename_chat(shared.chats(), &group, &chat, &sent.name)?;
    let revision = shared.chats().open(Folder::Group, &name)?.revision;
    Ok(Rendered(
        StatusCode::OK,
        Named {
            name,
            revision: revision.to_string(),
        },
    ))
}

/// Deletes a group's chat.
///
/// A group that was on it moves to its last remaining chat, or to a fresh one
/// when none is left.
#[utoipa::path(
    delete,
    path = "/groups/{group}/chats/{chat}",
    tag = "groups",
    operation_id = "deleteGroupChat",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT)),
    responses(
        (status = NO_CONTENT, description = "The chat is gone."),
        (status = NOT_FOUND, description = "No such group, or no such chat of it.", body = Failure),
    ),
)]
async fn delete(
    State(shared): State<Shared>,
    Path((group, chat)): Path<(String, String)>,
) -> Result<StatusCode, Error> {
    groups(&shared).delete_chat(shared.chats(), &group, &chat, now())?;
    Ok(StatusCode::NO_CONTENT)
}

/// Links a lorebook to one group chat.
#[utoipa::path(
    put,
    path = "/groups/{group}/chats/{chat}/world",
    tag = "worlds",
    operation_id = "linkGroupChatWorld",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT)),
    request_body = Linked,
    responses(
        (status = NO_CONTENT, description = "The chat is linked."),
        (status = NOT_FOUND, description = "No such group, or no such chat of it.", body = Failure),
    ),
)]
async fn link_world(
    State(shared): State<Shared>,
    Path((group, chat)): Path<(String, String)>,
    Json(linked): Json<Linked>,
) -> Result<StatusCode, Error> {
    let _held = holding(&shared, &group, &chat)?;
    linked_world(&shared, Folder::Group, &chat, linked.name.as_deref())
}

/// The routes over a group's chats.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(list, create))
        .routes(routes!(read, delete))
        .routes(routes!(open))
        .routes(routes!(rename))
        .routes(routes!(set_note))
        .routes(routes!(link_world))
}
