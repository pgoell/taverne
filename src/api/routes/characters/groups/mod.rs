use utoipa_axum::router::OpenApiRouter;

use crate::api::error::{Code, Error};
use crate::api::state::Shared;
use crate::store::chats::{Group, Groups};
use crate::store::settings::file::Settings;
use crate::store::settings::tags;

mod chats;
mod folder;

/// Every route over the groups: the groups themselves, their chats, and
/// turning a character's chat into a group chat.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .merge(folder::routes())
        .merge(chats::routes())
}

const GROUP: &str = "The group's id, which names its file.";
const CHAT: &str = "The chat's file name without `.jsonl`.";

/// Drops the group's tags from the tag map, as SillyTavern does when a group
/// is deleted. A group carries its tags under its id, where a character
/// carries them under its card file. The settings are written only when they
/// held any, and a data folder without `settings.json` has none to drop.
fn forget_tags(shared: &Shared, id: &str) -> Result<(), Error> {
    if super::tags::settings(shared)?.is_none() {
        return Ok(());
    }
    Settings::change(shared.data(), |settings| {
        tags::forget_key(settings, id);
        Ok(())
    })
}

/// Checks that the group names `chat`, so that one group's route cannot read
/// or change another group's chat out of the one `group chats` folder they
/// share.
fn in_group(group: &Group, chat: &str) -> Result<(), Error> {
    if group.chats().contains(&chat) {
        return Ok(());
    }
    Err(Error::new(
        Code::NotFound,
        format!("the group {:?} has no chat {chat:?}", group.id()),
    ))
}

/// The group `id`, once it is known to name `chat`.
pub(crate) fn holding(shared: &Shared, id: &str, chat: &str) -> Result<Group, Error> {
    let group = Groups::new(shared.data().clone()).get(id)?;
    in_group(&group, chat)?;
    Ok(group)
}
