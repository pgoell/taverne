//! The macros of text that enters a chat outside a prompt: the greeting a
//! chat opens on, and what the user sends or edits.
//!
//! SillyTavern runs `substituteParams` over the first message of a chat as it
//! shows it, and writes the result back into the chat (`messageFormatting`),
//! over each group member's greeting as it starts a group chat
//! (`getFirstCharacterMessage`), over what the user sends
//! (`sendMessageAsUser`) and over an edited message (`messageEditDone`)
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/script.js#L1805>).
//! The swipes of a greeting keep their macros, so each greeting picked later
//! is filled with the names of that moment.

use serde_json::Value;

use crate::format::card::Card;
use crate::format::chat::{Chat, Header};
use crate::prompt::build::context::Inputs;
use crate::prompt::build::group::party::{Member, Party};
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::context::{Clock, Context};
use crate::prompt::macros::engine::evaluate;
use crate::store::characters::Characters;
use crate::store::chats::{Folder, Group};
use crate::store::settings::file::Settings;
use crate::store::settings::personas::{self, Persona};

/// Where a chat lies, with what its macros read from there.
#[derive(Clone, Copy, Debug)]
pub(in crate::api::routes) enum Place<'a> {
    /// With the card of this file name, without `.png`.
    Card(&'a str),
    /// With this group.
    Group(&'a Group),
}

impl<'a> Place<'a> {
    /// The folder the chat's file lies in.
    pub fn folder(self) -> Folder<'a> {
        match self {
            Self::Card(card) => Folder::Card(card),
            Self::Group(_) => Folder::Group,
        }
    }
}

/// The macro context of one chat at this moment, for text a person reads in
/// the chat rather than a model in a prompt.
pub(in crate::api::routes) struct Filling {
    context: Context,
    variables: Variables,
}

impl Filling {
    /// The context of `chat`, which is the chat named `chat_id` with the
    /// character of `card`, or with no character for `None`.
    ///
    /// `{{random}}` and its kin draw on a seed the chat's name fixes, so a
    /// greeting shows the same draw each time it is read.
    pub fn new(settings: &Settings, card: Option<&Card>, chat: &Chat, chat_id: &str) -> Self {
        let persona = persona_of(settings, chat);
        let inputs = Inputs {
            card,
            persona: persona.as_ref(),
            chat: Some(chat),
            chat_id,
            clock: clock(),
            random_seed: seed(chat_id),
            model: "",
            input: "",
        };
        Self {
            context: Context {
                user: user_name(settings, chat),
                rules: settings.macro_rules(),
                ..inputs.context()
            },
            variables: inputs.variables(settings.variables()),
        }
    }

    /// The context of `chat` in `place` for a message from the character of
    /// the place's card, or in a group from the member whose card file is
    /// `avatar`, with the group macros `{{group}}`, `{{notChar}}` and
    /// `{{groupNotMuted}}` that member's turn reads.
    pub fn of_speaker(
        settings: &Settings,
        characters: &Characters,
        place: Place<'_>,
        avatar: Option<&str>,
        chat: &Chat,
        chat_id: &str,
    ) -> Self {
        let group = match place {
            Place::Card(card) => {
                let card = characters.read(card).ok();
                return Self::new(
                    settings,
                    card.as_ref().map(|found| &found.card),
                    chat,
                    chat_id,
                );
            }
            Place::Group(group) => group,
        };
        let cards: Vec<(&str, Card)> = group
            .members()
            .into_iter()
            .filter_map(|member| {
                let stem = member.strip_suffix(".png").unwrap_or(member);
                Some((member, characters.read(stem).ok()?.card))
            })
            .collect();
        let speaker = avatar.unwrap_or_default();
        let sender = cards
            .iter()
            .find(|(member, _)| *member == speaker)
            .map(|(_, card)| card);
        let mut filling = Self::new(settings, sender, chat, chat_id);
        let members: Vec<Member<'_>> = cards
            .iter()
            .map(|(avatar, card)| Member { avatar, card })
            .collect();
        let party = Party {
            group,
            members: &members,
            speaker,
        };
        filling.context = party.context(
            filling.context,
            chat.header().and_then(Header::metadata),
            &mut filling.variables,
        );
        filling
    }

    /// [`Filling::of_speaker`] for message `index` of `chat`.
    pub fn of_message(
        settings: &Settings,
        characters: &Characters,
        place: Place<'_>,
        chat: &Chat,
        chat_id: &str,
        index: usize,
    ) -> Self {
        let avatar = chat.message(index).and_then(|message| message.avatar());
        Self::of_speaker(settings, characters, place, avatar, chat, chat_id)
    }

    /// `text` with its macros resolved.
    pub fn fill(&mut self, text: &str) -> String {
        evaluate(text, &self.context, &mut self.variables)
    }

    /// Resolves the macros of the chat's greeting, see [`fill_greeting`], and
    /// keeps the variables they set in the chat.
    pub fn fill_greeting(&mut self, chat: &mut Chat) {
        let _filled = fill_greeting(chat, |text| self.fill(text));
        self.keep(chat);
    }

    /// Writes the chat's own variables into `chat` where the macros changed
    /// them.
    pub fn keep(&self, chat: &mut Chat) {
        let held = chat.header().and_then(Header::variables).cloned();
        if held.unwrap_or_default() != *self.variables.chat() {
            let _kept = chat.set_variables(self.variables.chat());
        }
    }
}

/// Resolves the macros of the chat's first message, through `fill`, where it
/// is the character's and not hidden: what `messageFormatting` does as it
/// shows message 0, and `Generate` before it builds the prompt
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/script.js#L4488>).
/// Answers the text it found and the text it wrote, when the two differ.
pub(in crate::api::routes) fn fill_greeting(
    chat: &mut Chat,
    mut fill: impl FnMut(&str) -> String,
) -> Option<Filled> {
    let text = chat
        .message(0)
        .filter(|message| !message.speaker().is_user() && !message.hidden())
        .map(|message| message.text().to_owned())?;
    let filled = fill(&text);
    if filled == text {
        return None;
    }
    let _edited = chat.edit(0, &filled);
    Some(Filled { text, filled })
}

/// A greeting [`fill_greeting`] resolved.
#[derive(Clone, Debug)]
pub(in crate::api::routes) struct Filled {
    /// What the chat held.
    pub text: String,
    /// What it holds now.
    pub filled: String,
}

impl Filled {
    /// Writes the resolved greeting into `chat` where its first message still
    /// holds the text it was resolved from.
    pub fn keep(&self, chat: &mut Chat) {
        if chat
            .message(0)
            .is_some_and(|message| message.text() == self.text)
        {
            let _edited = chat.edit(0, &self.filled);
        }
    }
}

/// The name the user writes under in `chat`: the chat's persona's, else the
/// settings' `username`, else SillyTavern's own default.
pub(in crate::api::routes) fn user_name(settings: &Settings, chat: &Chat) -> String {
    persona_of(settings, chat)
        .map(|persona| persona.name)
        .or_else(|| {
            settings
                .at(&["username"])
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "User".to_owned())
}

/// The persona `chat` is written with.
pub(in crate::api::routes) fn persona_of(settings: &Settings, chat: &Chat) -> Option<Persona> {
    personas::for_chat(settings, &header_of(chat))
}

/// The chat's first line, or an empty object for a chat with none.
pub(in crate::api::routes) fn header_of(chat: &Chat) -> Value {
    Value::Object(
        chat.header()
            .map(Header::fields)
            .cloned()
            .unwrap_or_default(),
    )
}

/// This moment, in the zone the server runs in.
pub(in crate::api::routes) fn clock() -> Clock {
    let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
    Clock {
        now: now.timestamp().as_millisecond(),
        offset: now.offset().seconds() / 60,
    }
}

/// The seed `{{random}}` and its kin draw on in a chat's greeting, fixed by
/// the chat's name.
pub(in crate::api::routes) fn seed(chat_id: &str) -> u64 {
    chat_id.bytes().fold(FNV_OFFSET, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
    })
}

/// FNV-1a, 64 bits (<http://www.isthe.com/chongo/tech/comp/fnv/index.html>),
/// which hashes a name to the same number on every build, as `std`'s hasher
/// does not promise to.
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;
