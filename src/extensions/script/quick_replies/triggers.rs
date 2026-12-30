//! The eight automatic quick reply runs.
//!
//! `AutoExecuteHandler` has one method per trigger, each checking whether
//! quick replies are on and whether a running quick reply holds triggers off
//! before it runs anything
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/AutoExecuteHandler.js>).
//! Here each one is fired where the server does what SillyTavern's event
//! stood for, and each answers the quick replies that ran, as `Set.Label`, so
//! a caller can tell what a chat did and a test can say what should have
//! happened.
//!
//! A run has no client: its output is dropped and a command that would ask
//! the browser for something is answered empty, so one cannot hold a chat.
//! A run that fails is logged and the next one still runs, which is what
//! `performAutoExecute` does with its `catch`.
//!
//! A trigger fired in the middle of a write takes the revision the caller
//! holds and moves it to the chat's revision after the runs, since a quick
//! reply that writes the chat changes it and the caller's next write would
//! be refused as stale.

use tracing::warn;

use super::run;
use super::sets::{self, Found, Trigger};
use crate::api::state::Shared;
use crate::extensions::script::run::Site;
use crate::extensions::script::run::error::Error;
use crate::store::chats::Revision;

/// Runs the quick replies of `executeOnStartup`, once per server.
///
/// SillyTavern runs them when the browser has read the data folder and a chat
/// is open (`APP_READY`). A server has no open chat of its own, so this is
/// the first chat a client opens, which is also the first moment a run has a
/// chat to work in.
pub async fn startup(state: &Shared, card: Option<&str>, chat: &str) -> Vec<String> {
    if !state.quick_replies().starting() {
        return Vec::new();
    }
    fire(state, &site(card, chat), Trigger::Startup).await.ran
}

/// Runs the quick replies of `executeOnChatChange`, which a client reports
/// when it opens a chat.
pub async fn chat_changed(state: &Shared, card: Option<&str>, chat: &str) -> Vec<String> {
    fire(state, &site(card, chat), Trigger::ChatChange)
        .await
        .ran
}

/// Runs the quick replies of `executeOnNewChat`, when a chat is created.
pub async fn new_chat(
    state: &Shared,
    card: Option<&str>,
    chat: &str,
    revision: &mut Revision,
) -> Vec<String> {
    let site = site(card, chat);
    let fired = fire(state, &site, Trigger::NewChat).await;
    moved(state, &site, &fired, revision);
    fired.ran
}

/// Runs the quick replies of `executeOnUser`, once the user's message is in
/// the chat.
pub async fn user_message(
    state: &Shared,
    card: Option<&str>,
    chat: &str,
    revision: &mut Revision,
) -> Vec<String> {
    let site = site(card, chat);
    let fired = fire(state, &site, Trigger::User).await;
    moved(state, &site, &fired, revision);
    fired.ran
}

/// Runs the quick replies of `executeOnAi`, once a reply is in the chat.
pub async fn ai_message(
    state: &Shared,
    card: Option<&str>,
    chat: &str,
    revision: &mut Revision,
) -> Vec<String> {
    let site = site(card, chat);
    let fired = fire(state, &site, Trigger::Ai).await;
    moved(state, &site, &fired, revision);
    fired.ran
}

/// Runs the quick replies of `executeBeforeGeneration`, before the prompt of
/// a reply is built, so that what one writes is in that prompt.
pub async fn before_generation(
    state: &Shared,
    card: Option<&str>,
    chat: &str,
    revision: &mut Revision,
) -> Vec<String> {
    let site = site(card, chat);
    let fired = fire(state, &site, Trigger::BeforeGeneration).await;
    moved(state, &site, &fired, revision);
    fired.ran
}

/// Runs the quick replies of `executeOnGroupMemberDraft`, once a group's
/// round has picked the member who answers next.
pub async fn group_member_draft(
    state: &Shared,
    chat: &str,
    revision: &mut Revision,
) -> Vec<String> {
    let site = site(None, chat);
    let fired = fire(state, &site, Trigger::GroupMemberDraft).await;
    moved(state, &site, &fired, revision);
    fired.ran
}

/// Runs the quick replies whose `automationId` an activated world info entry
/// carries.
pub async fn world_info(
    state: &Shared,
    card: Option<&str>,
    chat: &str,
    ids: &[String],
    revision: &mut Revision,
) -> Vec<String> {
    let site = site(card, chat);
    if ids.is_empty() || !allowed(state, &site) {
        return Vec::new();
    }
    let fired = match sets::automated(state, &site, ids) {
        Ok(found) => ran(state, &site, found).await,
        Err(error) => {
            warn!(error = %error, "the quick reply sets of an automation id");
            Fired::default()
        }
    };
    moved(state, &site, &fired, revision);
    fired.ran
}

/// The chat a trigger fires in: a card's chat, or a group chat, which has no
/// card of its own.
fn site(card: Option<&str>, chat: &str) -> Site {
    Site {
        card: card.map(str::to_owned),
        chat: chat.to_owned(),
    }
}

/// What a trigger did: the quick replies that ran, and whether any was
/// started at all, since one that failed may have written the chat before.
#[derive(Default)]
struct Fired {
    ran: Vec<String>,
    tried: bool,
}

/// Moves `revision` to the chat's revision when a quick reply was started,
/// as one may have written the chat.
fn moved(state: &Shared, site: &Site, fired: &Fired, revision: &mut Revision) {
    if !fired.tried {
        return;
    }
    match state.chats().open(site.folder(), &site.chat) {
        Ok(opened) => *revision = opened.revision,
        Err(error) => warn!(error = %error, "the chat after its quick replies"),
    }
}

async fn fire(state: &Shared, site: &Site, trigger: Trigger) -> Fired {
    if !allowed(state, site) {
        return Fired::default();
    }
    match sets::triggered(state, site, trigger) {
        Ok(found) => ran(state, site, found).await,
        Err(error) => {
            warn!(trigger = trigger.field(), error = %error, "the quick reply sets of a trigger");
            Fired::default()
        }
    }
}

/// Whether an automatic run may happen at all: quick replies are on, and no
/// quick reply running in this chat holds them off.
fn allowed(state: &Shared, site: &Site) -> bool {
    let Ok(settings) = sets::read_settings(state) else {
        return false;
    };
    sets::enabled(&settings) && !state.quick_replies().prevented(site)
}

/// Runs each quick reply in turn and answers those that had a script, by
/// `Set.Label`.
async fn ran(state: &Shared, site: &Site, found: Vec<Found>) -> Fired {
    let tried = !found.is_empty();
    let mut sources = Vec::new();
    for one in found {
        let source = one.source();
        match run::alone(state, site, &one).await {
            Ok(true) => sources.push(source),
            Ok(false) => {}
            Err(error) => warn!(
                quick_reply = %source,
                kind = kind_without_message(&error),
                position = ?error.position(),
                "a quick reply failed"
            ),
        }
    }
    Fired {
        ran: sources,
        tried,
    }
}

fn kind_without_message(error: &Error) -> &'static str {
    match error {
        Error::Aborted { .. } => "aborted",
        Error::Refused { .. } => "refused",
        Error::TooDeep => "too deep",
        Error::StepLimitExceeded { .. } => "step limit exceeded",
        Error::TimedOut { .. } => "timed out",
        Error::Unreadable(_) => "unreadable",
    }
}
