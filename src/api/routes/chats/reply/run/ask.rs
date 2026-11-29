//! Asking for a reply from the library, over a chat the caller names rather
//! than one a request named.
//!
//! A script's generation commands come through here, so they go through the
//! turn, the provider, the streaming and the saving the reply route goes
//! through: the reply SillyTavern's own route would write is what lands in the
//! chat, the other devices watch it arrive over the change feed, and the one
//! reply slot a chat has means `DELETE .../reply` and `/stop` end it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::sync::{Notify, mpsc};

use super::Reply;
use crate::api::error::{Code, Error};
use crate::api::routes::chats::messages::filling;
use crate::api::routes::chats::now;
use crate::api::routes::chats::reply::turn::cast::{Cast, Home};
use crate::api::routes::chats::reply::turn::{self, Wanted};
use crate::api::routes::chats::reply::{Done, Kind, Slot, key_of, save_user};
use crate::api::state::Shared;
use crate::format::chat::{Header, NewMessage, Speaker};
use crate::prompt::macros::context::variables::Variables;
use crate::provider::error::ProviderError;
use crate::provider::openrouter::client::KEY_VAR;
use crate::store::settings::secrets::Service;

/// How long a generation waits for the chat's one reply slot, which is how
/// long SillyTavern's `/trigger` waits for `is_send_press` to clear before it
/// gives up.
const WAIT: Duration = Duration::from_secs(10);

/// How often it looks again while it waits.
const SLICE: Duration = Duration::from_millis(100);

/// How many of the reply's own events are held while the caller drains them.
const EVENTS: usize = 64;

/// What a generation outside the reply route asks for.
pub(crate) struct Asking {
    /// The card whose folder holds the chat.
    pub card: String,
    /// The chat's file name without `.jsonl`.
    pub chat: String,
    pub kind: Kind,
    /// The instruction a quiet reply answers.
    pub instruction: String,
    /// The character that answers, when it is another than the chat's own
    /// card, which is what `/ask` wants.
    pub speaker: Option<String>,
    /// A message to put in the chat as the user's before the reply is asked
    /// for.
    pub send: Option<String>,
    /// The tokens the reply may run to, over the preset's.
    pub length: Option<u32>,
    /// The stop strings this one request carries, besides the preset's.
    pub stop: Vec<String>,
    /// The variables the prompt's macros read and write, over the ones the
    /// chat file and the settings hold.
    pub variables: Option<Variables>,
}

impl Asking {
    /// A generation of `kind` over that chat, with nothing else asked for.
    pub(crate) fn new(card: &str, chat: &str, kind: Kind) -> Self {
        Self {
            card: card.to_owned(),
            chat: chat.to_owned(),
            kind,
            instruction: String::new(),
            speaker: None,
            send: None,
            length: None,
            stop: Vec::new(),
            variables: None,
        }
    }
}

/// What a generation left behind.
pub(crate) struct Answered {
    /// The text the model sent, whether or not the chat kept it.
    pub text: String,
    /// What went wrong, with the provider or with saving. What arrived before
    /// it is kept all the same.
    pub error: Option<Error>,
    /// The two variable stores as the generation left them on disk, so a
    /// caller that holds them in memory can take back what the prompt wrote.
    pub variables: Variables,
}

impl Answered {
    fn of(done: Done, variables: Variables) -> Self {
        let kept = done
            .message
            .as_ref()
            .and_then(|message| message.get("mes"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        Self {
            text: done.text.or(kept).unwrap_or_default(),
            error: done.error,
            variables,
        }
    }
}

/// The chat's reply slot while one generation holds it: the signal that stops
/// that generation, and the key the slot gives back when it is dropped.
struct Held {
    stop: Arc<Notify>,
    slot: Slot,
}

impl Held {
    /// The chat's key among the replies under way, which the reply reads the
    /// prompt it last sent under.
    fn key(&self) -> &str {
        self.slot.key()
    }
}

/// Asks for the reply `asking` wants and waits for it.
///
/// The chat is opened afresh, so the caller carries no revision. A reply
/// already under way to the same chat is waited out for [`WAIT`], as
/// SillyTavern waits, and refused after that.
pub(crate) async fn generate(shared: &Shared, asking: Asking) -> Result<Answered, Error> {
    let held = claim(shared, &asking.card, &asking.chat).await?;
    let kept = asking.variables.clone().unwrap_or_default();
    let done = asked(shared, &asking, &held).await?;
    Ok(Answered::of(done, stored(shared, &asking, kept)))
}

/// The two variable stores as the generation left them: the chat's own out of
/// the chat file it saved, and the shared ones out of the settings. A
/// generation that brought no text at all saved neither, so what the caller
/// handed in stands.
fn stored(shared: &Shared, asking: &Asking, kept: Variables) -> Variables {
    let home = Home::Card(asking.card.clone());
    let Ok(opened) = shared.chats().open(home.folder(), &asking.chat) else {
        return kept;
    };
    let Ok(settings) = shared.settings() else {
        return kept;
    };
    Variables::new(
        opened.chat.header().and_then(Header::variables),
        settings.variables(),
    )
}

/// Stops the generation under way to that chat, and answers whether there was
/// one, which is what `/stop` returns.
pub(crate) fn interrupt(shared: &Shared, card: &str, chat: &str) -> bool {
    shared.replies().stop(&key_of(card, chat))
}

async fn claim(shared: &Shared, card: &str, chat: &str) -> Result<Held, Error> {
    let key = key_of(card, chat);
    let began = Instant::now();
    loop {
        if let Some(stop) = shared.replies().start(&key) {
            return Ok(Held {
                stop,
                slot: Slot {
                    replies: Arc::clone(shared.replies()),
                    key,
                },
            });
        }
        if began.elapsed() >= WAIT {
            return Err(Error::new(
                Code::Conflict,
                "a reply to this chat is under way",
            ));
        }
        tokio::time::sleep(SLICE).await;
    }
}

/// Builds the turn, saves the user's message, runs the reply and drains its
/// stream, which nobody out here reads: the other devices are told over the
/// change feed instead.
async fn asked(shared: &Shared, asking: &Asking, held: &Held) -> Result<Done, Error> {
    let (key, _source) = shared
        .key(Service::OpenRouter)?
        .ok_or_else(|| ProviderError::NoKey {
            var: KEY_VAR.to_owned(),
        })?;
    let home = Home::Card(asking.card.clone());
    let cast = Cast {
        speaker: asking
            .speaker
            .clone()
            .unwrap_or_else(|| asking.card.clone()),
        ensemble: None,
        home: Some(home.clone()),
    };
    let opened = shared.chats().open(home.folder(), &asking.chat)?;
    let sent = match asking.send.as_deref() {
        Some(text) if !text.trim().is_empty() => {
            let name = filling::user_name(&shared.settings()?, &opened.chat);
            Some(NewMessage::new(Speaker::User(name), text.to_owned(), now()))
        }
        _ => None,
    };
    let mut turn = turn::prepare(
        shared,
        &cast,
        &asking.chat,
        opened.chat,
        sent,
        Wanted {
            kind: asking.kind,
            instruction: &asking.instruction,
            model: None,
            variables: asking.variables.clone(),
        },
    )
    .await?;
    turn.ready(shared).await;
    if asking.speaker.is_some() {
        turn.avatar = Some(cast.avatar());
    }
    if let Some(length) = asking.length {
        turn.request.sampling.max_tokens = Some(length);
    }
    turn.request
        .sampling
        .stop
        .extend(asking.stop.iter().cloned());
    let (out, mut events) = mpsc::channel(EVENTS);
    let revision = save_user(
        shared,
        &home,
        &asking.chat,
        turn.user.take(),
        opened.revision,
        &out,
    )?;
    let reply = Reply {
        shared: shared.clone(),
        home,
        chat: asking.chat.clone(),
        revision,
        turn,
        key,
        stop: Arc::clone(&held.stop),
        slot: held.key().to_owned(),
        out,
    };
    let running = tokio::spawn(reply.run());
    while events.recv().await.is_some() {}
    running
        .await
        .map_err(|_| Error::new(Code::Internal, "the reply did not run to its end"))
}
