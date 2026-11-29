//! Who answers a turn: the speaker's card, the group they answer in, and
//! where the chat lies.

use crate::api::error::{Code, Error};
use crate::api::state::Shared;
use crate::format::card::Card;
use crate::prompt::build::group::party::Member;
use crate::store::characters::Characters;
use crate::store::chats::{Folder as ChatFolder, Group};

/// Who answers a turn, and the group they answer in, if any.
pub(in crate::api::routes::chats::reply) struct Cast {
    /// The card file, without `.png`, of the character who answers.
    pub(in crate::api::routes::chats::reply) speaker: String,
    pub(in crate::api::routes::chats::reply) ensemble: Option<Ensemble>,
    /// Where the chat lies, when that is not where [`Cast::home`] would look
    /// for it. `/ask` has another character answer in this chat, so the
    /// speaker is not the card whose folder holds it.
    pub(in crate::api::routes::chats::reply) home: Option<Home>,
}

/// A group and the cards of its members that were found, in the group's
/// order, each with its card file.
#[derive(Clone)]
pub(in crate::api::routes::chats::reply) struct Ensemble {
    pub(in crate::api::routes::chats::reply) group: Group,
    pub(in crate::api::routes::chats::reply) cards: Vec<(String, Card)>,
}

impl Ensemble {
    /// The group's members, with the cards the store holds for them.
    pub(in crate::api::routes::chats::reply) fn read(shared: &Shared, group: Group) -> Self {
        let characters = Characters::new(shared.data().clone());
        let cards = group
            .members()
            .into_iter()
            .filter_map(|avatar| {
                let stem = avatar.strip_suffix(".png")?;
                let card = characters.read(stem).ok()?.card;
                Some((avatar.to_owned(), card))
            })
            .collect();
        Self { group, cards }
    }

    pub(in crate::api::routes::chats::reply) fn members(&self) -> Vec<Member<'_>> {
        self.cards
            .iter()
            .map(|(avatar, card)| Member { avatar, card })
            .collect()
    }
}

/// Where a chat lies: with a card's chats, or with the group chats.
#[derive(Clone, Debug)]
pub(in crate::api::routes::chats::reply) enum Home {
    Card(String),
    Group,
}

impl Home {
    pub(in crate::api::routes::chats::reply) fn folder(&self) -> ChatFolder<'_> {
        match self {
            Self::Card(card) => ChatFolder::Card(card),
            Self::Group => ChatFolder::Group,
        }
    }

    /// The card whose chat it is, or none for a group chat.
    pub(in crate::api::routes::chats::reply) fn card(&self) -> Option<&str> {
        match self {
            Self::Card(card) => Some(card),
            Self::Group => None,
        }
    }
}

impl Cast {
    /// Where the chat lies.
    pub(in crate::api::routes::chats::reply) fn home(&self) -> Home {
        if let Some(home) = &self.home {
            return home.clone();
        }
        match self.ensemble {
            Some(_) => Home::Group,
            None => Home::Card(self.speaker.clone()),
        }
    }

    pub(in crate::api::routes::chats::reply) fn avatar(&self) -> String {
        format!("{}.png", self.speaker)
    }

    /// The speaker's card: from the group's cards in a group, else from the
    /// store.
    pub(in crate::api::routes::chats::reply) fn card(
        &self,
        shared: &Shared,
    ) -> Result<Card, Error> {
        let avatar = self.avatar();
        let found = self.ensemble.as_ref().and_then(|ensemble| {
            ensemble
                .cards
                .iter()
                .find(|(file, _)| *file == avatar)
                .map(|(_, card)| card.clone())
        });
        match found {
            Some(card) => Ok(card),
            None if self.ensemble.is_some() => Err(Error::new(
                Code::NotFound,
                "the speaker is no member of the group",
            )),
            None => Ok(Characters::new(shared.data().clone())
                .read(&self.speaker)?
                .card),
        }
    }
}
