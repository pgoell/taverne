//! The macro [`Context`] a prompt is built with, read from the values one turn
//! has at hand: the character's card, the persona, the chat and the clock.
//!
//! SillyTavern reads these from browser globals: `MacroEnvBuilder` in
//! `public/scripts/macros.js` and `getCharacterCardFieldsLazy` in
//! `public/script.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/script.js>).
//! A server has no globals, so one struct of borrowed values stands in for
//! them and a builder reads no files and no clock of its own.
//!
//! The card's fields arrive trimmed and otherwise as the card holds them,
//! which is what `{{description}}` and its siblings resolve to. Whether a
//! field's macros are resolved once more where it goes into the prompt, and
//! whether its newlines are collapsed, is the builder's to decide, because the
//! two builders differ there.

use std::sync::Arc;

use serde_json::{Map, Value};

use crate::format::card::Card;
use crate::format::chat::Chat;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::context::{Clock, Context, Message};
use crate::store::settings::personas::Persona;

/// Which turn the prompt asks the model for, SillyTavern's generation `type`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Kind<'a> {
    /// The character's next reply.
    #[default]
    Normal,
    /// More of the chat's last message, which the prompt ends in unfinished.
    Continue,
    /// The persona's next message, written for the person at the keyboard.
    Impersonate,
    /// An answer to this instruction, which goes last in the prompt and whose
    /// reply never enters the chat: `generateQuietPrompt`, with its macros
    /// still to resolve.
    Quiet(&'a str),
}

/// `chat_metadata.pick_reroll_seed`, which `/reroll-pick` raises to move every
/// `{{pick}}` in the chat to another item.
const PICK_REROLL_SEED: &str = "pick_reroll_seed";

/// `chat_metadata.lastInContextMessageId`, the first message the last prompt
/// still had room for.
const LAST_IN_CONTEXT: &str = "lastInContextMessageId";

/// Everything one turn reads a macro [`Context`] from.
///
/// The fields a context preset decides, [`Context::instruct`] and the chat and
/// example separators among them, are left at their defaults: a caller fills
/// them over [`Inputs::context`] with `..`, because only a text completion
/// prompt has them.
pub struct Inputs<'a> {
    /// The character the chat is with, or `None` for a chat with none.
    pub card: Option<&'a Card>,
    /// The persona the user writes under, or `None` when they have none.
    pub persona: Option<&'a Persona>,
    /// The chat, or `None` before it has been started.
    pub chat: Option<&'a Chat>,
    /// The chat's id, which SillyTavern takes from the chat's file name
    /// without its extension. Only `{{pick}}` reads it.
    pub chat_id: &'a str,
    /// The moment the time macros read, and the zone they read it in.
    pub clock: Clock,
    /// What `{{random}}` and `{{roll}}` draw on. A fresh value per prompt
    /// makes each prompt draw afresh; holding it still makes every draw
    /// repeatable.
    pub random_seed: u64,
    /// The model that will answer, `{{model}}`.
    pub model: &'a str,
    /// What the user has typed and not yet sent, `{{input}}`.
    pub input: &'a str,
}

impl Inputs<'_> {
    /// The context these values make.
    ///
    /// `{{group}}` and `{{charIfNotGroup}}` answer the character's own chat name,
    /// which is what `MacroEnvBuilder` fills them with for a one-on-one chat.
    ///
    /// ```
    /// use taverne::format::card::Card;
    /// use taverne::prompt::build::context::Inputs;
    /// use taverne::prompt::macros::context::Clock;
    ///
    /// let card = Card {
    ///     name: "Zoe".to_owned(),
    ///     description: "  A surveyor.  ".to_owned(),
    ///     ..Card::default()
    /// };
    /// let context = Inputs {
    ///     card: Some(&card),
    ///     persona: None,
    ///     chat: None,
    ///     chat_id: "Zoe - 2026-11-29",
    ///     clock: Clock::default(),
    ///     random_seed: 7,
    ///     model: "openai/gpt-4o",
    ///     input: "",
    /// }
    /// .context();
    ///
    /// assert_eq!(context.char, "Zoe");
    /// assert_eq!(context.description, "A surveyor.");
    /// assert_eq!(context.group, "Zoe");
    /// ```
    pub fn context(&self) -> Context {
        let card = self.card;
        let name = field(card, Card::chat_name);
        Context {
            user: field(self.persona, |persona| &persona.name),
            group: name.clone(),
            char: name,
            description: field(card, |card| &card.description),
            personality: field(card, |card| &card.personality),
            scenario: field(card, |card| &card.scenario),
            persona: field(self.persona, |persona| &persona.description),
            mes_examples: field(card, |card| &card.mes_example),
            char_prompt: field(card, |card| &card.system_prompt),
            char_instruction: field(card, |card| &card.post_history_instructions),
            char_version: field(card, |card| &card.character_version),
            input: self.input.to_owned(),
            model: self.model.to_owned(),
            clock: self.clock,
            chat_id: self.chat_id.to_owned(),
            pick_reroll_seed: self.metadata_number(PICK_REROLL_SEED).unwrap_or(0),
            random_seed: self.random_seed,
            messages: self.messages(),
            first_included_message_id: self
                .metadata_number(LAST_IN_CONTEXT)
                .and_then(|id| usize::try_from(id).ok()),
            ..Context::default()
        }
    }

    /// The variables the macros read and write: the chat's own, from the
    /// chat's header, and `global`, which the caller reads from
    /// `settings.json` through
    /// [`Settings::variables`](crate::store::settings::file::Settings::variables).
    ///
    /// The store comes back out of the builder for the caller to save, so a
    /// `{{setvar}}` in a prompt outlives the turn that ran it.
    pub fn variables(&self, global: Option<&Map<String, Value>>) -> Variables {
        Variables::new(self.header_variables(), global)
    }

    fn header_variables(&self) -> Option<&Map<String, Value>> {
        self.chat?.header()?.variables()
    }

    fn metadata_number(&self, key: &str) -> Option<u64> {
        self.chat?.header()?.metadata()?.get(key)?.as_u64()
    }

    /// The chat as the macros read it, oldest message first. A line the file
    /// holds that is not a message is left out, as it is everywhere else.
    fn messages(&self) -> Arc<[Message]> {
        let Some(chat) = self.chat else {
            return Arc::default();
        };
        chat.messages()
            .map(|message| Message {
                name: (*message.speaker().name()).to_owned(),
                text: message.text().to_owned(),
                is_user: message.speaker().is_user(),
                is_system: message.hidden(),
                send_date: message.send_date().map(|date| date.time.unix_millis()),
                swipes: swipes(&message),
                swipe_id: message.shown_swipe(),
            })
            .collect()
    }
}

/// The swipes of a message, or `None` when it was never swiped, which is what
/// SillyTavern's own missing `swipes` key comes to.
fn swipes(message: &crate::format::chat::Message<'_>) -> Option<Vec<String>> {
    let count = message.swipe_count();
    if count == 0 {
        return None;
    }
    Some(
        (0..count)
            .map(|index| message.swipe(index).unwrap_or_default().to_owned())
            .collect(),
    )
}

/// A field of the card or the persona, trimmed as
/// `getCharacterCardFieldsLazy` trims it, and empty when there is none.
fn field<T>(source: Option<&T>, read: impl Fn(&T) -> &str) -> String {
    source.map_or_else(String::new, |found| read(found).trim().to_owned())
}
