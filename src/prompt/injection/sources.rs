//! What an extension prompt is read from, and the one pass that raises them
//! all: the author's note, the character's depth prompt, the persona's
//! description, and the world info entries that go around the note or into the
//! chat.
//!
//! The order follows SillyTavern's `Generate` in `public/script.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/script.js>):
//! `setFloatingPrompt` writes the author's note with the character's own note
//! folded in, `getWorldInfoPrompt` wraps that in the world info entries that
//! sit around the note, and `addPersonaDescriptionExtensionPrompt` wraps that
//! in the persona's description and raises the rest.

use crate::format::card::DepthPrompt;
use crate::prompt::injection::note::{CharaNote, Note};
use crate::prompt::injection::prompts::{
    AUTHORS_NOTE, DEPTH_PROMPT, PERSONA_DESCRIPTION, Place, Prompts,
};
use crate::prompt::injection::summary::{MEMORY, Summary};
use crate::prompt::world_info::activation::{Activated, Active};
use crate::prompt::world_info::book;
use crate::store::settings::personas::{Persona, Position, Role};

/// Everything the injection pass reads.
pub struct Sources<'a> {
    /// The chat's author's note.
    pub note: &'a Note,
    /// The note the character carries, when the settings keep one for it.
    pub chara_note: Option<&'a CharaNote>,
    /// The card's `extensions.depth_prompt`. Its text goes in trimmed;
    /// collapsing the newlines in it, which `baseChatReplace` does for every
    /// card field alike, is the builder's work.
    pub depth_prompt: Option<&'a DepthPrompt>,
    /// The depth prompts of a group's members, when the group joins their
    /// cards: each raised under its own key, in place of
    /// [`Self::depth_prompt`], as `getGroupDepthPrompts` has them.
    pub member_depth_prompts: &'a [DepthPrompt],
    /// The persona the chat is written with.
    pub persona: Option<&'a Persona>,
    /// The world info entries the chat activated, for the ones that sit around
    /// the author's note or at a depth of the chat.
    pub world_info: Option<&'a Activated>,
    /// How many of the chat's messages the persona sent, which is what the
    /// author's note's interval counts.
    pub user_messages: usize,
    /// The chat's latest summary, in its template.
    pub summary: Option<&'a Summary>,
}

impl Sources<'_> {
    /// The extension prompts these sources raise.
    ///
    /// The author's note is raised only on a turn its interval reaches, and
    /// the entries and the description that go around it are raised only with
    /// it, because SillyTavern folds them into the note's own text and leaves
    /// them out on every other turn.
    pub fn gather(&self) -> Prompts {
        let mut raised = Prompts::default();
        if let Some(summary) = self.summary {
            raised.set(
                MEMORY,
                &summary.text,
                summary.place,
                summary.depth,
                summary.role,
            );
        }
        if self.note.fires(self.user_messages) {
            let text = self.note_text();
            raised.set(
                AUTHORS_NOTE,
                &text,
                self.note.place,
                self.note.depth,
                self.note.role,
            );
        }
        if self.member_depth_prompts.is_empty()
            && let Some(depth_prompt) = self.depth_prompt
        {
            raise_depth_prompt(&mut raised, DEPTH_PROMPT, depth_prompt);
        }
        for (index, depth_prompt) in self.member_depth_prompts.iter().enumerate() {
            raise_depth_prompt(
                &mut raised,
                &format!("{DEPTH_PROMPT}_{index}"),
                depth_prompt,
            );
        }
        if let Some(persona) = self.described_persona()
            && persona.position == Position::AtDepth
        {
            raised.set(
                PERSONA_DESCRIPTION,
                &persona.description,
                Place::InChat,
                persona.depth,
                persona.role,
            );
        }
        for group in self
            .world_info
            .map(|found| found.at_depth.as_slice())
            .unwrap_or_default()
        {
            let depth = i64::try_from(group.depth).unwrap_or(i64::MAX);
            let role = role_of_entry(group.role);
            raised.set(
                &world_info_key(depth, role),
                &joined(&group.entries),
                Place::InChat,
                depth,
                role,
            );
        }
        raised
    }

    /// The author's note's text, with everything SillyTavern folds into it
    /// before it is raised.
    fn note_text(&self) -> String {
        let folded = match self.chara_note {
            Some(chara) => chara.apply(&self.note.text),
            None => self.note.text.clone(),
        };
        self.with_persona(&self.with_world_info(&folded))
    }

    /// `note` between the world info entries that sit above and below it,
    /// as `getWorldInfoPrompt` writes them around it. The one newline the join
    /// leaves at each end when there are no such entries comes off again, as
    /// its `replace(/(^\n)|(\n$)/g, '')` takes it off.
    fn with_world_info(&self, note: &str) -> String {
        let Some(activated) = self.world_info else {
            return note.to_owned();
        };
        let wrapped = format!(
            "{}\n{note}\n{}",
            joined(&activated.an_top),
            joined(&activated.an_bottom)
        );
        let trimmed = wrapped.strip_prefix('\n').unwrap_or(&wrapped);
        trimmed.strip_suffix('\n').unwrap_or(trimmed).to_owned()
    }

    /// `note` with the persona's description above or below it, as
    /// `addPersonaDescriptionExtensionPrompt` writes it for
    /// `TOP_AN` and `BOTTOM_AN`.
    fn with_persona(&self, note: &str) -> String {
        let Some(persona) = self.described_persona() else {
            return note.to_owned();
        };
        match persona.position {
            Position::TopAuthorsNote => format!("{}\n{note}", persona.description),
            Position::BottomAuthorsNote => format!("{note}\n{}", persona.description),
            _ => note.to_owned(),
        }
    }

    /// The persona, when it has a description to put anywhere.
    /// `addPersonaDescriptionExtensionPrompt` leaves at once without one.
    fn described_persona(&self) -> Option<&Persona> {
        self.persona
            .filter(|persona| !persona.description.is_empty())
            .filter(|persona| persona.position != Position::Nowhere)
    }
}

/// `inject_ids.CUSTOM_WI_DEPTH_ROLE` of `public/scripts/constants.js`. Its
/// lower-case letters sort it below every other in-chat prompt at the same
/// depth.
fn world_info_key(depth: i64, role: Role) -> String {
    format!("customDepthWI_{depth}_{}", role.number())
}

fn joined(entries: &[Active]) -> String {
    entries
        .iter()
        .map(|entry| entry.content.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn role_of_entry(role: book::Role) -> Role {
    match role {
        book::Role::System => Role::System,
        book::Role::User => Role::User,
        book::Role::Assistant => Role::Assistant,
    }
}

/// `getExtensionPromptRoleByName`, which the card's `depth_prompt.role` goes
/// through. A name it knows none of reads as the system's turn.
fn raise_depth_prompt(raised: &mut Prompts, key: &str, depth_prompt: &DepthPrompt) {
    raised.set(
        key,
        depth_prompt.prompt.trim(),
        Place::InChat,
        depth_prompt.depth,
        role_of_name(&depth_prompt.role),
    );
}

fn role_of_name(name: &str) -> Role {
    match name {
        "user" => Role::User,
        "assistant" => Role::Assistant,
        _ => Role::System,
    }
}
