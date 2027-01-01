//! The extension prompts a turn raises, and the chat they are spliced into.
//!
//! Follows `extension_prompts` and its `setExtensionPrompt`,
//! `getExtensionPrompt` and `doChatInject` in SillyTavern's `public/script.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/script.js>),
//! and `populationInjectionPrompts` in
//! `public/scripts/openai.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/openai.js>).
//!
//! A prompt's role is [`crate::store::settings::personas::Role`], which is SillyTavern's
//! `extension_prompt_roles`: the persona's description is one of these
//! prompts, so both read the one enum.
//!
//! One thing is simpler here than in `getExtensionPrompt`: a prompt whose text
//! is whitespace alone leaves a separator behind there, which the caller then
//! trims off at one end only. [`Prompts::text`] and [`Prompts::at_depth`] trim
//! both ends, so such a prompt leaves nothing behind at all.

use std::ops::Range;

use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::engine::evaluate;
use crate::prompt::template::instruct::{self, Line, Turn};
use crate::store::settings::personas::Role;

/// `MAX_INJECTION_DEPTH`: how deep `doChatInject` looks. A prompt below it is
/// never asked for, so it never goes in.
const MAX_DEPTH: i64 = 10_000;

/// The separator `getExtensionPrompt` joins the prompts of one place with.
const SEPARATOR: &str = "\n";

/// The key the author's note is raised under, `MODULE_NAME` of
/// `public/scripts/extensions/authors-note.js`. The digit in front sorts it
/// above every other prompt at the same depth, which the comment there asks
/// for.
pub const AUTHORS_NOTE: &str = "2_floating_prompt";

/// The key the character's depth prompt is raised under,
/// `inject_ids.DEPTH_PROMPT` of `public/scripts/constants.js`.
pub const DEPTH_PROMPT: &str = "DEPTH_PROMPT";

/// The key the persona's description is raised under, the `INJECT_TAG` of
/// `addPersonaDescriptionExtensionPrompt`.
pub const PERSONA_DESCRIPTION: &str = "PERSONA_DESCRIPTION";

/// Where an extension prompt goes. The numbers are `extension_prompt_types`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Place {
    /// `NONE`: nowhere.
    None,
    /// `IN_PROMPT`: below the story string, the `anchorAfter` it renders with.
    #[default]
    InPrompt,
    /// `IN_CHAT`: between the messages, [`Prompt::depth`] of them from the end.
    InChat,
    /// `BEFORE_PROMPT`: above the story string, its `anchorBefore`.
    BeforePrompt,
    /// A number this version of taverne knows no place for, which is nowhere
    /// because `getExtensionPrompt` is only ever asked for the three places
    /// above.
    Other(i64),
}

impl Place {
    /// Reads the number a chat's metadata or the settings hold.
    pub fn of(number: i64) -> Self {
        match number {
            -1 => Self::None,
            0 => Self::InPrompt,
            1 => Self::InChat,
            2 => Self::BeforePrompt,
            other => Self::Other(other),
        }
    }

    /// The number this place is stored as. A place taverne knows no name for
    /// answers the number it was read from, so a round trip leaves it alone.
    pub fn number(self) -> i64 {
        match self {
            Self::None => -1,
            Self::InPrompt => 0,
            Self::InChat => 1,
            Self::BeforePrompt => 2,
            Self::Other(other) => other,
        }
    }
}

/// One extension prompt, as `setExtensionPrompt` stores it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Prompt {
    /// The key it is raised under, which decides its order against the other
    /// prompts of the same place.
    pub key: String,
    /// World info has already run its macros. The rest resolves on read.
    pub text: String,
    literals: Vec<Range<usize>>,
    pub place: Place,
    /// How many messages from the end of the chat it goes in at, for
    /// [`Place::InChat`].
    pub depth: i64,
    pub role: Role,
}

pub(super) enum Part<'a> {
    Template(&'a str),
    Lore(&'a str),
}

impl Prompt {
    pub(crate) fn resolve(&self, context: &Context, variables: &mut Variables) -> String {
        if self.literals.is_empty() {
            return evaluate(&self.text, context, variables);
        }
        let mut out = String::new();
        let mut start = 0;
        for range in &self.literals {
            out.push_str(&evaluate(
                &self.text[start..range.start],
                context,
                variables,
            ));
            out.push_str(&self.text[range.clone()]);
            start = range.end;
        }
        out.push_str(&evaluate(&self.text[start..], context, variables));
        out
    }
}

/// Every extension prompt a turn raises, by key.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Prompts {
    raised: Vec<Prompt>,
}

impl Prompts {
    /// Raises `text` under `key`, replacing what that key held, as
    /// `setExtensionPrompt` does. A prompt with no text is dropped instead,
    /// which is what `getExtensionPrompt`'s filter on the value comes to.
    pub fn set(&mut self, key: &str, text: &str, place: Place, depth: i64, role: Role) {
        self.set_parts(key, &[Part::Template(text)], place, depth, role);
    }

    pub(super) fn set_parts(
        &mut self,
        key: &str,
        parts: &[Part<'_>],
        place: Place,
        depth: i64,
        role: Role,
    ) {
        self.raised.retain(|prompt| prompt.key != key);
        let mut text = String::new();
        let mut literals = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            if index > 0 {
                text.push_str(SEPARATOR);
            }
            match part {
                Part::Template(raw) => text.push_str(raw),
                Part::Lore(resolved) => {
                    let start = text.len();
                    text.push_str(resolved);
                    literals.push(start..text.len());
                }
            }
        }
        if text.is_empty() {
            return;
        }
        let prompt = Prompt {
            key: key.to_owned(),
            text,
            literals,
            place,
            depth,
            role,
        };
        let at = self
            .raised
            .partition_point(|raised| raised.key < prompt.key);
        self.raised.insert(at, prompt);
    }

    /// The prompt `key` holds, or `None` when it holds none. The chat
    /// completion builder reads [`AUTHORS_NOTE`] through this, because
    /// `preparePromptsForChatCompletion` gives the note its own entry in the
    /// prompt manager rather than joining it with the others.
    pub fn get(&self, key: &str) -> Option<&Prompt> {
        self.raised.iter().find(|prompt| prompt.key == key)
    }

    /// The text of every prompt at `place`, joined by key and with its macros
    /// resolved, as `getExtensionPrompt` answers it for [`Place::InPrompt`]
    /// and [`Place::BeforePrompt`]: the story string's `anchorAfter` and
    /// `anchorBefore`.
    pub fn text(&self, place: Place, context: &Context, variables: &mut Variables) -> String {
        self.joined(|prompt| prompt.place == place, context, variables)
    }

    /// The text of every [`Place::InChat`] prompt that goes in `depth`
    /// messages from the end of the chat as `role`, joined by key and with its
    /// macros resolved.
    pub fn at_depth(
        &self,
        depth: i64,
        role: Role,
        context: &Context,
        variables: &mut Variables,
    ) -> String {
        self.joined(
            |prompt| prompt.place == Place::InChat && prompt.depth == depth && prompt.role == role,
            context,
            variables,
        )
    }

    /// The keys of the [`Place::InChat`] prompts that go in `depth` messages
    /// from the end as `role`, in the order [`Prompts::at_depth`] joins their
    /// texts. A builder names them as the source of the message it makes of
    /// them.
    pub fn keys_at_depth(&self, depth: i64, role: Role) -> Vec<&str> {
        self.raised
            .iter()
            .filter(|prompt| prompt.place == Place::InChat && prompt.depth == depth)
            .filter(|prompt| prompt.role == role)
            .map(|prompt| prompt.key.as_str())
            .collect()
    }

    /// Every depth an [`Place::InChat`] prompt goes in at, shallowest first
    /// and each once. Never past `MAX_INJECTION_DEPTH`, which is as deep as
    /// SillyTavern looks. A builder walks these rather than every depth
    /// SillyTavern's own loop runs through.
    pub fn depths(&self) -> Vec<i64> {
        let mut depths: Vec<i64> = self
            .raised
            .iter()
            .filter(|prompt| prompt.place == Place::InChat)
            .map(|prompt| prompt.depth)
            .filter(|depth| (0..=MAX_DEPTH).contains(depth))
            .collect();
        depths.sort_unstable();
        depths.dedup();
        depths
    }

    /// Moves moving in-chat injections (`depth > 0`) and volatile prompt-head
    /// injections (summaries, vector recall, and interval-gated author's notes)
    /// to depth 0 in the uncached tail so the cached prefix stays unchanged.
    pub fn stabilize(&mut self, authors_note_dynamic: bool) {
        use crate::prompt::injection::summary::MEMORY;
        use crate::prompt::injection::vectors::recall::{CHAT, DATA_BANK};
        for prompt in &mut self.raised {
            if prompt.place == Place::InChat && prompt.depth > 0 {
                prompt.depth = 0;
                continue;
            }
            let volatile = matches!(prompt.key.as_str(), MEMORY | CHAT | DATA_BANK)
                || (authors_note_dynamic && prompt.key == AUTHORS_NOTE);
            if volatile && matches!(prompt.place, Place::BeforePrompt | Place::InPrompt) {
                prompt.place = Place::InChat;
                prompt.depth = 0;
            }
        }
    }

    fn joined(
        &self,
        wanted: impl Fn(&Prompt) -> bool,
        context: &Context,
        variables: &mut Variables,
    ) -> String {
        let mut joined = String::new();
        let mut raw = Vec::new();
        for prompt in self.raised.iter().filter(|prompt| wanted(prompt)) {
            if prompt.literals.is_empty() {
                raw.push(prompt.text.trim());
                continue;
            }
            if !raw.is_empty() {
                joined.push_str(&evaluate(&raw.join(SEPARATOR), context, variables));
                joined.push_str(SEPARATOR);
                raw.clear();
            }
            joined.push_str(prompt.resolve(context, variables).trim());
            joined.push_str(SEPARATOR);
        }
        joined.push_str(&evaluate(raw.join(SEPARATOR).trim(), context, variables));
        joined.trim().to_owned()
    }
}

/// One message of the prompt's chat: a message of the chat itself, or one the
/// injection step put between them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Message {
    pub role: instruct::Role,
    /// The author's name, which an instruct template's `{{name}}` reads and
    /// which goes in front of the text when the template asks for names.
    pub name: String,
    pub text: String,
    /// Whether the injection step put this message in rather than the chat.
    pub injected: bool,
}

impl Message {
    /// The message as a line for an instruct template, which is how a text
    /// completion prompt writes it. `turn` and `many_authors` come from where
    /// the message sits in the prompt, which only the builder knows.
    pub fn line(&self, turn: Turn, many_authors: bool) -> Line<'_> {
        Line {
            name: &self.name,
            text: &self.text,
            role: self.role,
            turn,
            many_authors,
        }
    }
}

/// `chat` with every [`Place::InChat`] prompt spliced in at its depth, as
/// `doChatInject` and `populationInjectionPrompts` splice them.
///
/// A depth of zero goes below the newest message, one above it, and so on.
/// The three roles of one depth go in together, assistant first and system
/// last, so the system note sits closest to the turn the model answers.
///
/// `continuing` moves a depth of zero to one, which `doChatInject` does for a
/// continued message. The chat completion builder passes `false`, because
/// `populateChatCompletion` takes the continued message out of the list before
/// it splices.
pub fn splice(
    prompts: &Prompts,
    chat: &[Message],
    context: &Context,
    variables: &mut Variables,
    continuing: bool,
) -> Vec<Message> {
    let mut newest_first: Vec<Message> = chat.iter().rev().cloned().collect();
    let mut inserted = 0;
    for depth in prompts.depths() {
        let block = block(prompts, depth, context, variables);
        if block.is_empty() {
            continue;
        }
        let reached = if continuing && depth == 0 { 1 } else { depth };
        let at = usize::try_from(reached)
            .unwrap_or(usize::MAX)
            .saturating_add(inserted)
            .min(newest_first.len());
        inserted += block.len();
        newest_first.splice(at..at, block);
    }
    newest_first.reverse();
    newest_first
}

/// The messages one depth contributes, in the order `doChatInject` pushes
/// them: system, then user, then assistant. The chat is newest first while
/// they are spliced in, so reversing it puts the system one last.
fn block(
    prompts: &Prompts,
    depth: i64,
    context: &Context,
    variables: &mut Variables,
) -> Vec<Message> {
    let roles = [
        (Role::System, instruct::Role::System),
        (Role::User, instruct::Role::User),
        (Role::Assistant, instruct::Role::Assistant),
    ];
    roles
        .into_iter()
        .filter_map(|(role, speaks_as)| {
            let text = prompts.at_depth(depth, role, context, variables);
            (!text.is_empty()).then(|| Message {
                role: speaks_as,
                name: author(speaks_as, context).to_owned(),
                text,
                injected: true,
            })
        })
        .collect()
}

/// The name an injected message carries. `doChatInject` leaves the name of a
/// system note empty and `formatMessageHistoryItem` then falls back to the
/// character's name, so that is the name its `{{name}}` resolves to.
fn author(role: instruct::Role, context: &Context) -> &str {
    match role {
        instruct::Role::User => &context.user,
        instruct::Role::Assistant | instruct::Role::System => &context.char,
    }
}
