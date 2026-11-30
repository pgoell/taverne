//! The macros of a finished picture prompt, which SillyTavern resolves with
//! `substituteParams` once the prefixes are round it, so that a prefix or a
//! message that names `{{char}}` or `{{user}}` reaches the image model as the
//! name itself.

use crate::api::error::Error;
use crate::api::routes::chats::messages::filling::user_name;
use crate::api::state::Shared;
use crate::format::card::Card;
use crate::format::chat::{Chat, Header};
use crate::prompt::build::context::Inputs;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::context::{Clock, Context};
use crate::prompt::macros::engine::evaluate;
use crate::store::settings::personas;
use serde_json::Value;

/// What the macros of a picture prompt read: the chat they are drawn for and
/// the card it is with. One draw reads each once and hands this down, so
/// [`super::subject::of`] takes it too rather than reading them again.
pub(super) struct Where<'a> {
    pub card: &'a Card,
    pub chat: &'a Chat,
    /// The chat's file name without `.jsonl`, which `{{pick}}` reads.
    pub chat_id: &'a str,
    /// The image model, `{{model}}`.
    pub model: &'a str,
}

/// Every text of `texts` with its macros resolved.
///
/// The variables a macro writes are dropped rather than saved: a picture
/// prompt is not a turn of the chat, and the quiet generation that wrote it
/// has already saved what it changed.
pub(super) fn resolved(
    shared: &Shared,
    at: &Where<'_>,
    texts: [&str; 3],
) -> Result<[String; 3], Error> {
    let settings = shared.settings()?;
    let header = Value::Object(
        at.chat
            .header()
            .map(Header::fields)
            .cloned()
            .unwrap_or_default(),
    );
    let persona = personas::for_chat(&settings, &header);
    let context = Context {
        user: user_name(&settings, at.chat),
        rules: settings.macro_rules(),
        ..Inputs {
            card: Some(at.card),
            persona: persona.as_ref(),
            chat: Some(at.chat),
            chat_id: at.chat_id,
            clock: now(),
            random_seed: seed(),
            model: at.model,
            input: "",
        }
        .context()
    };
    let mut variables = Variables::new(
        at.chat.header().and_then(Header::variables),
        settings.variables(),
    );
    Ok(texts.map(|text| evaluate(text, &context, &mut variables)))
}

/// This moment, in the zone the server runs in.
fn now() -> Clock {
    let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
    Clock {
        now: now.timestamp().as_millisecond(),
        offset: now.offset().seconds() / 60,
    }
}

/// A fresh seed, so that every `{{random}}` of a prefix draws afresh.
fn seed() -> u64 {
    let mut bytes = [0u8; 8];
    getrandom::getrandom(&mut bytes).expect("the system has a random source");
    u64::from_le_bytes(bytes)
}
