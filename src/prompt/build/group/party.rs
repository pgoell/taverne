//! A group as one member's turn reads it: the names the group macros answer,
//! and, when the group joins its members' cards, the joined fields and every
//! member's depth prompt.
//!
//! Follows `getGroupCharacterCardsLazy`, `getGroupDepthPrompts` and
//! `getGroupNames` in SillyTavern's `public/scripts/group-chats.js`, and the
//! `{{group}}`, `{{groupNotMuted}}` and `{{notChar}}` values of
//! `substituteParams` in `public/script.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/group-chats.js#L427>).

use serde_json::{Map, Value};

use crate::format::card::{Card, DepthPrompt};
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::engine::evaluate;
use crate::store::chats::{Generation, Group};

/// One member whose card was found.
#[derive(Clone, Copy, Debug)]
pub struct Member<'a> {
    /// The card file, `Bob.png`, which the group lists.
    pub avatar: &'a str,
    pub card: &'a Card,
}

/// The group, its members' cards in the group's order, and who speaks.
#[derive(Clone, Copy, Debug)]
pub struct Party<'a> {
    pub group: &'a Group,
    /// The members whose card was found. A member whose card is gone is left
    /// out everywhere, as SillyTavern leaves it out.
    pub members: &'a [Member<'a>],
    /// The card file of the member about to speak.
    pub speaker: &'a str,
}

/// The card fields SillyTavern overrides with the group's joined ones.
struct Field {
    /// What `<FIELDNAME>` in the join prefix and suffix stands for.
    label: &'static str,
    read: fn(&Card) -> &str,
    /// Applied to a member's trimmed text before it is joined.
    prepare: fn(&str) -> String,
}

const DESCRIPTION: Field = Field {
    label: "Description",
    read: |card| &card.description,
    prepare: str::to_owned,
};

const PERSONALITY: Field = Field {
    label: "Personality",
    read: |card| &card.personality,
    prepare: str::to_owned,
};

const SCENARIO: Field = Field {
    label: "Scenario",
    read: |card| &card.scenario,
    prepare: str::to_owned,
};

const EXAMPLES: Field = Field {
    label: "Example Messages",
    read: |card| &card.mes_example,
    prepare: |text| {
        if text.starts_with("<START>") {
            text.to_owned()
        } else {
            format!("<START>\n{text}")
        }
    },
};

impl Party<'_> {
    /// Every member's chat name, in the group's order: what `getGroupNames`
    /// answers, which the builders stop at and strip from a reply.
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        self.members
            .iter()
            .map(|member| member.card.chat_name().to_owned())
            .collect()
    }

    fn speaker_card(&self) -> Option<&Card> {
        self.members
            .iter()
            .find(|member| member.avatar == self.speaker)
            .map(|member| member.card)
    }

    fn is_muted(&self, member: &Member<'_>) -> bool {
        self.group.muted().contains(&member.avatar)
    }

    /// `context` for the speaker's turn: `{{group}}`, `{{groupNotMuted}}` and
    /// `{{notChar}}` from the members, and, when the group joins its cards,
    /// the description, personality, scenario and examples joined over them.
    /// `metadata` is the chat's `chat_metadata`, whose `scenario` and
    /// `mes_example` win over the joined ones.
    pub fn context(
        &self,
        context: Context,
        metadata: Option<&Map<String, Value>>,
        variables: &mut Variables,
    ) -> Context {
        let names = self.names();
        let unmuted: Vec<String> = self
            .members
            .iter()
            .filter(|member| !self.is_muted(member))
            .map(|member| member.card.chat_name().to_owned())
            .collect();
        let speaker = self
            .speaker_card()
            .map(|card| card.chat_name().to_owned())
            .unwrap_or_else(|| context.char.clone());
        let mut others: Vec<String> = names
            .iter()
            .filter(|name| **name != speaker)
            .cloned()
            .collect();
        others.push(context.user.clone());
        let mut context = Context {
            group: names.join(", "),
            group_not_muted: unmuted.join(", "),
            not_char: others.join(", "),
            char: speaker,
            ..context
        };
        if !self.joins() {
            return context;
        }
        let set = |key: &str| {
            metadata
                .and_then(|found| found.get(key))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_owned()
        };
        let (scenario, examples) = (set("scenario"), set("mes_example"));
        let description = self.join(&DESCRIPTION, &context, variables);
        let personality = self.join(&PERSONALITY, &context, variables);
        let scenario = self
            .replaced(&scenario, &context, &context.char, variables)
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| self.join(&SCENARIO, &context, variables));
        let examples = self
            .replaced(&examples, &context, &context.char, variables)
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| self.join(&EXAMPLES, &context, variables));
        context.description = description;
        context.personality = personality;
        context.scenario = scenario;
        context.mes_examples = examples;
        context
    }

    /// The depth prompts of the members, the muted ones but the speaker left
    /// out, each with its macros resolved for its own member. Empty when the
    /// group swaps cards, which leaves the speaker's own depth prompt in play.
    pub fn depth_prompts(&self, context: &Context, variables: &mut Variables) -> Vec<DepthPrompt> {
        if self.group.generation() == Some(Generation::Swap) || self.group.generation().is_none() {
            return Vec::new();
        }
        let mut found = Vec::new();
        for member in self.members {
            if self.is_muted(member) && member.avatar != self.speaker {
                continue;
            }
            let own = &member.card.extensions.depth_prompt;
            let text = self
                .replaced(
                    own.prompt.trim(),
                    context,
                    member.card.chat_name(),
                    variables,
                )
                .unwrap_or_default();
            if !text.is_empty() {
                found.push(DepthPrompt {
                    prompt: text,
                    ..own.clone()
                });
            }
        }
        found
    }

    /// Whether the group's cards are joined: a mode other than swapping and a
    /// member to join.
    fn joins(&self) -> bool {
        matches!(
            self.group.generation(),
            Some(Generation::Append | Generation::AppendDisabled)
        ) && !self.members.is_empty()
    }

    /// `collectField`: each member's field with the group's prefix and suffix
    /// around it, one line each, a muted member left out unless it speaks or
    /// the group joins muted members too.
    fn join(&self, field: &Field, context: &Context, variables: &mut Variables) -> String {
        let with_muted = self.group.generation() == Some(Generation::AppendDisabled);
        let prefix = self.group.fields().get("generation_mode_join_prefix");
        let suffix = self.group.fields().get("generation_mode_join_suffix");
        let mut parts = Vec::new();
        for member in self.members {
            if self.is_muted(member) && member.avatar != self.speaker && !with_muted {
                continue;
            }
            let name = member.card.chat_name();
            let value = (field.read)(member.card).trim();
            if value.is_empty() {
                continue;
            }
            let value = labelled(&(field.prepare)(value), field.label);
            let mut around = |template: Option<&Value>| {
                let text = labelled(
                    template.and_then(Value::as_str).unwrap_or_default(),
                    field.label,
                );
                self.replaced(&text, context, name, variables)
                    .unwrap_or_default()
            };
            let (before, after) = (around(prefix), around(suffix));
            let value = self
                .replaced(value.trim(), context, name, variables)
                .unwrap_or_default();
            let part = format!("{before}{value}{after}");
            if !part.is_empty() {
                parts.push(part);
            }
        }
        parts.join("\n")
    }

    /// `baseChatReplace(text, null, name)`: the macros resolved with `name` as
    /// `{{char}}` and without the card's own fields, and every `\r` gone.
    /// `None` for an empty text.
    fn replaced(
        &self,
        text: &str,
        context: &Context,
        name: &str,
        variables: &mut Variables,
    ) -> Option<String> {
        if text.is_empty() {
            return None;
        }
        let context = Context {
            char: name.to_owned(),
            description: String::new(),
            personality: String::new(),
            scenario: String::new(),
            mes_examples: String::new(),
            ..context.clone()
        };
        Some(evaluate(text, &context, variables).replace('\r', ""))
    }
}

/// `text` with `<FIELDNAME>`, in any case, replaced by `label`.
fn labelled(text: &str, label: &str) -> String {
    const TAG: &str = "<fieldname>";
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut rest = 0;
    for (at, _) in lower.match_indices(TAG) {
        out.push_str(&text[rest..at]);
        out.push_str(label);
        rest = at + TAG.len();
    }
    out.push_str(&text[rest..]);
    out
}
