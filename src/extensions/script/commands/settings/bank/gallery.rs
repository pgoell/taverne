use serde_json::Value as Json;

use super::super::{Command, refused};
use crate::extensions::script::commands::chat::card_named;
use crate::extensions::script::commands::{Act, Arg, Call};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::store::characters::Characters;
use crate::store::data_dir::attachments::Attachments;

/// The character gallery: the pictures that lie beside a card.
pub const COMMANDS: &[Command] = &[Command {
    names: &["list-gallery", "lg"],
    shape: Shape::NONE,
    named: &[Arg::text("char"), Arg::text("group")],
    act: Act::Now(list),
}];

/// `/list-gallery` answers the URL of every picture in the gallery of the
/// card the run's chat belongs to, as a JSON array, and `char=` names
/// another card's.
///
/// SillyTavern also takes `group=`, which names a group by its id. taverne's
/// script runs belong to a character's chat, so a group's gallery is turned
/// down rather than answered empty.
fn list(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    if call.named.has("group") {
        return Err(Error::refused(
            "group= is not supported: a script runs in a character's chat",
        ));
    }
    let Some(card) = wanted(call) else {
        return Err(Error::refused("this run belongs to no character's chat"));
    };
    let folder = folder(call, &card)?;
    let found = Attachments::new(call.run.state().data().clone())
        .gallery(&folder)
        .map_err(refused)?;
    Ok(Value::Text(
        Json::Array(found.into_iter().map(Json::String).collect()).to_string(),
    ))
}

/// The card whose gallery is wanted: the one `char=` names, else the run's. A
/// name no card answers to is handed on, for the refusal to name it.
fn wanted(call: &Call<'_, '_>) -> Option<String> {
    call.named
        .text("char")
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .map(|name| card_named(call.run, &name).map_or(name, |card| card.stem))
        .or_else(|| call.run.site().card.clone())
}

/// Which folder under `user/images` holds the card's pictures: the one its
/// `extensions.gallery_folder` names, else its own name, which is
/// SillyTavern's `getGalleryFolder`.
fn folder(call: &Call<'_, '_>, card: &str) -> Result<String, Error> {
    let found = Characters::new(call.run.state().data().clone())
        .read(card)
        .map_err(refused)?;
    let named = found
        .card
        .extensions
        .unknown
        .get("gallery_folder")
        .and_then(Json::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned);
    Ok(named.unwrap_or(found.card.name))
}
