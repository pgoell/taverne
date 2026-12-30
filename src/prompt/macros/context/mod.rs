/// The two stores the `{{setvar}}` family reads and writes.
pub mod variables;

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::prompt::template::instruct::Instruct;

/// A chat message, holding the fields the macros read from SillyTavern's
/// message objects.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Message {
    /// Who sent the message (`name`), empty when unknown.
    pub name: String,
    /// The message text (`mes`).
    pub text: String,
    /// Whether the persona sent it (`is_user`).
    pub is_user: bool,
    /// Whether it is a system note (`is_system`).
    pub is_system: bool,
    /// When it was sent, in milliseconds since the Unix epoch, which
    /// `{{idle_duration}}` measures from. SillyTavern keeps `send_date` as
    /// text in several shapes, so the caller reads it rather than the engine.
    pub send_date: Option<i64>,
    /// The message's swipes, when it has any.
    pub swipes: Option<Vec<String>>,
    /// Which swipe is shown (`swipe_id`), counted from zero.
    pub swipe_id: Option<usize>,
}

impl Message {
    /// Whether a swipe has been asked for but not yet written. SillyTavern
    /// marks this by pointing `swipe_id` one past the last swipe, and skips such
    /// a message when it looks for the last message.
    fn swipe_unfinished(&self) -> bool {
        let Some(swipes) = &self.swipes else {
            return false;
        };
        self.swipe_id.is_some_and(|shown| shown >= swipes.len())
    }
}

/// The moment the time macros read, and the zone they read it in.
///
/// SillyTavern's time macros call `moment()`, which answers the browser's clock
/// in the browser's own zone. A server has neither, so the caller says which
/// moment and which zone it means. A clock nobody filled stands at the epoch,
/// under UTC.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clock {
    /// Milliseconds since the Unix epoch.
    pub now: i64,
    /// The zone's offset at that moment, in minutes east of UTC.
    pub offset: i32,
}

/// Which of SillyTavern's two macro engines resolves a text.
///
/// SillyTavern 1.19.0 keeps both and switches between them on
/// `power_user.experimental_macro_engine`, which is on in a fresh
/// installation. A preset written before that engine arrived can rely on the
/// order the one before it resolved in, so the choice travels with the values
/// the macros read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rules {
    /// The engine SillyTavern 1.19.0 runs unless the user turns it off: one
    /// pass in the order the text is written, and what a macro answers is
    /// never scanned again.
    #[default]
    Current,
    /// The engine before it: one macro at a time over the whole text, in an
    /// order of its own, each one reading what the ones before it wrote.
    ///
    /// Two rules follow from that, and presets written for that engine rely on
    /// both. Every `{{setvar}}` runs before any `{{getvar}}`, wherever the two
    /// stand in the text. And a macro that writes a macro has it resolved, as
    /// long as the name it wrote belongs to a later phase.
    ///
    /// What this does not reproduce is the regular expression each of that
    /// engine's macros carried (`evaluateMacros` of `public/scripts/macros.js`).
    /// Those read their arguments in shapes of their own, and read nothing
    /// nested at all: `{{getvar::{{user}}}}` reached that engine's `{{getvar}}`
    /// as the name `{{user`. Here every macro keeps the arguments SillyTavern's
    /// current parser gives it, and a macro nested in an argument is resolved
    /// once its own phase comes. Neither does this bring back the names that
    /// engine did not have: a macro of this registry that is younger than it
    /// resolves in the phase that does what it does. `{{if}}`, which that
    /// engine lacked, resolves its condition and its kept branch phase by
    /// phase within their own text.
    Legacy,
}

/// Everything the macros can look up, and which engine's rules read it. The
/// prompt builder fills it, so the engine itself reads no files and no global
/// state.
///
/// Every field but [`Context::rules`] is a name SillyTavern's `MacroEnv`
/// carries, or a value one of its macros reaches for in the running program, so
/// filling it is a copy rather than a decision. A field left empty makes its
/// macro expand to the empty string, which is what SillyTavern does for a
/// missing value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Context {
    /// Which engine's rules resolve the text.
    pub rules: Rules,
    /// The instruct template in force, or `None` when instruct mode is off.
    /// Every `{{instruct...}}` macro then expands to the empty string, as
    /// SillyTavern's `registerInstructMacros` does for a disabled template.
    pub instruct: Option<Instruct>,
    /// `{{defaultSystemPrompt}}`, `{{instructSystem}}`,
    /// `{{instructSystemPrompt}}`: the system prompt's text, or `None` when the
    /// system prompt is off.
    pub system_prompt: Option<String>,
    /// `{{chatStart}}`: the context template's chat start marker.
    pub chat_start: String,
    /// `{{exampleSeparator}}`, `{{chatSeparator}}`: the context template's
    /// separator between example chats.
    pub example_separator: String,
    /// `{{user}}`: the persona's name.
    pub user: String,
    /// `{{char}}`: the character's name.
    pub char: String,
    /// `{{group}}` and `{{charIfNotGroup}}`: the group members' names, comma
    /// separated. SillyTavern's `MacroEnvBuilder` puts the character's name
    /// here for a one-on-one chat, so the caller does that too; the engine does
    /// not fall back to [`Context::char`] on its own.
    pub group: String,
    /// `{{groupNotMuted}}`: the same names without the muted members.
    pub group_not_muted: String,
    /// `{{notChar}}`: every participant's name but the one about to speak.
    pub not_char: String,
    /// `{{description}}`, `{{charDescription}}`.
    pub description: String,
    /// `{{personality}}`, `{{charPersonality}}`.
    pub personality: String,
    /// `{{scenario}}`, `{{charScenario}}`.
    pub scenario: String,
    /// `{{persona}}`: the persona's description.
    pub persona: String,
    /// `{{mesExamples}}`, `{{mesExamplesRaw}}`: the card's dialogue examples,
    /// as the card stores them.
    pub mes_examples: String,
    /// `{{charPrompt}}`: the card's main prompt override.
    pub char_prompt: String,
    /// Whether the card's main prompt override replaces the system prompt,
    /// which is SillyTavern's `power_user.prefer_character_prompt`. Only
    /// `{{systemPrompt}}` reads it.
    pub prefer_char_prompt: bool,
    /// `{{charInstruction}}`, `{{charJailbreak}}`: the card's post-history
    /// instructions.
    pub char_instruction: String,
    /// `{{charDepthPrompt}}`: the card's note at depth.
    pub char_depth_prompt: String,
    /// `{{charCreatorNotes}}`, `{{creatorNotes}}`: the card's creator notes.
    pub creator_notes: String,
    /// `{{charFirstMessage}}`, `{{greeting}}`: the card's first message.
    pub first_message: String,
    /// `{{greeting::1}}` and up: the card's alternate greetings, the first of
    /// them at one.
    pub alternate_greetings: Vec<String>,
    /// `{{charVersion}}`, `{{version}}`, `{{char_version}}`.
    pub char_version: String,
    /// `{{charPrefix}}`: the card's positive image generation prompt prefix.
    pub image_prefix: String,
    /// `{{charNegativePrefix}}`: the card's negative one.
    pub image_negative_prefix: String,
    /// `{{input}}`: what the user has typed and not yet sent.
    pub input: String,
    /// `{{model}}`: the model that will answer.
    pub model: String,
    /// `{{isMobile}}`: whether the client that asked is a mobile one.
    pub is_mobile: bool,
    /// `{{lastGenerationType}}`: what the last request was for, such as
    /// `normal`, `swipe`, `continue`, `impersonate` or `quiet`. Empty until
    /// one has been made.
    pub last_generation_type: String,
    /// `{{hasExtension::name}}`: the extensions that are turned on. A name this
    /// does not carry reads as `false`, whether it is installed or not.
    pub extensions: Vec<String>,
    /// `{{maxPrompt}}`, `{{maxPromptTokens}}`: how many tokens the prompt may
    /// take, which is the context minus the answer.
    pub max_prompt: usize,
    /// `{{maxContext}}`, `{{maxContextTokens}}`: the context's size in tokens.
    pub max_context: usize,
    /// `{{maxResponse}}`, `{{maxResponseTokens}}`: how many tokens the answer
    /// may take.
    pub max_response: usize,
    /// `{{authorsNote}}`: the chat's author's note.
    pub authors_note: String,
    /// `{{charAuthorsNote}}`: the character's own author's note.
    pub char_authors_note: String,
    /// `{{defaultAuthorsNote}}`: the author's note a new chat starts with.
    pub default_authors_note: String,
    /// `{{reasoningPrefix}}`: what stands before a reasoning block.
    pub reasoning_prefix: String,
    /// `{{reasoningSuffix}}`: what stands after one.
    pub reasoning_suffix: String,
    /// `{{reasoningSeparator}}`: what stands between the reasoning and the
    /// answer.
    pub reasoning_separator: String,
    /// `{{summary}}`: the chat's latest summary, which SillyTavern's memory
    /// extension writes.
    pub summary: String,
    /// `{{defaultExpression}}`: the expression to fall back to.
    pub default_expression: String,
    /// `{{lastExpression}}`: the expression last used.
    pub last_expression: String,
    /// `{{availableExpressions}}`: every expression the classifier offers,
    /// which the macro writes comma separated.
    pub available_expressions: Vec<String>,
    /// `{{outlet::key}}`: the world info outlet prompts, by their keys.
    pub outlets: BTreeMap<String, String>,
    /// `{{original}}`: the text a prompt override replaces. `None` leaves
    /// `{{original}}` in the text untouched. The first `{{original}}` of a run
    /// consumes the value and every later one is empty, as SillyTavern's
    /// one-shot `env.functions.original` does.
    pub original: Option<String>,
    /// What `{{time}}`, `{{date}}`, `{{weekday}}`, `{{isotime}}`,
    /// `{{isodate}}`, `{{datetimeformat}}`, `{{timeDiff}}` and
    /// `{{idle_duration}}` read.
    pub clock: Clock,
    /// The chat's id, which SillyTavern takes from the chat's file name. Only
    /// `{{pick}}` reads it, to hold one chat's picks apart from another's.
    pub chat_id: String,
    /// The chat metadata's `pick_reroll_seed`, which `/reroll-pick` raises to
    /// move every `{{pick}}` in the chat to another item. Zero, what a fresh
    /// chat carries, stays out of the seed, as it does in SillyTavern.
    pub pick_reroll_seed: u64,
    /// What `{{random}}` and `{{roll}}` draw on. SillyTavern asks the browser
    /// for fresh entropy at every call, so a caller that wants the same fills
    /// this with a fresh value per prompt; holding it still makes every draw
    /// repeatable.
    pub random_seed: u64,
    /// The chat, oldest message first, shared so a copy of the context with
    /// one field changed does not copy the chat.
    pub messages: Arc<[Message]>,
    /// `{{firstIncludedMessageId}}`: the chat metadata's
    /// `lastInContextMessageId`, the first message the context still holds.
    pub first_included_message_id: Option<usize>,
    /// `{{firstDisplayedMessageId}}`: the first message the client is showing,
    /// which SillyTavern reads off the browser's own chat view. A server is
    /// told rather than reading it, and `None` leaves the macro empty.
    pub first_displayed_message_id: Option<usize>,
}

impl Context {
    /// The index of the last message that `keep` accepts. `skip_unfinished`
    /// passes over a message whose swipe is still being written, which is what
    /// SillyTavern's `exclude_swipe_in_propress` does.
    fn last_index(&self, skip_unfinished: bool, keep: impl Fn(&Message) -> bool) -> Option<usize> {
        self.messages
            .iter()
            .enumerate()
            .rev()
            .find(|(_, message)| !(skip_unfinished && message.swipe_unfinished()) && keep(message))
            .map(|(index, _)| index)
    }

    fn text_of(&self, index: Option<usize>) -> String {
        index.map_or_else(String::new, |index| self.messages[index].text.clone())
    }

    /// `{{lastMessage}}`.
    pub(super) fn last_message(&self) -> String {
        self.text_of(self.last_index(true, |_| true))
    }

    /// `{{lastMessageId}}`, empty when the chat holds no message.
    pub(super) fn last_message_id(&self) -> String {
        number_or_empty(self.last_index(true, |_| true))
    }

    /// `{{lastUserMessage}}`.
    pub(super) fn last_user_message(&self) -> String {
        self.text_of(self.last_index(true, |message| message.is_user && !message.is_system))
    }

    /// `{{lastCharMessage}}`.
    pub(super) fn last_char_message(&self) -> String {
        self.text_of(self.last_index(true, |message| !message.is_user && !message.is_system))
    }

    /// `{{firstIncludedMessageId}}`.
    pub(super) fn first_included_id(&self) -> String {
        number_or_empty(self.first_included_message_id)
    }

    /// `{{firstDisplayedMessageId}}`.
    pub(super) fn first_displayed_id(&self) -> String {
        number_or_empty(self.first_displayed_message_id)
    }

    /// `{{lastSwipeId}}`: how many swipes the last message has. Counts the
    /// message whose swipe is still being written, unlike `{{lastMessageId}}`.
    pub(super) fn last_swipe_id(&self) -> String {
        let index = self.last_index(false, |_| true);
        number_or_empty(
            index
                .and_then(|index| self.messages[index].swipes.as_ref())
                .map(Vec::len),
        )
    }

    /// `{{currentSwipeId}}`: which swipe of the last message is shown, counted
    /// from one.
    pub(super) fn current_swipe_id(&self) -> String {
        let index = self.last_index(false, |_| true);
        number_or_empty(
            index
                .and_then(|index| self.messages[index].swipe_id)
                .map(|id| id + 1),
        )
    }

    /// When the message `{{idle_duration}}` measures from was sent.
    ///
    /// SillyTavern walks the chat backwards, passes over system notes, passes
    /// over the newest message it finds, and takes the newest one the persona
    /// sent before that (`time-macros.js`, `getTimeSinceLastMessage`). So the
    /// answer is the message before the one being answered, not the one that
    /// just arrived.
    pub(super) fn idle_since(&self) -> Option<i64> {
        let mut passed_newest = false;
        for message in self.messages.iter().rev() {
            if message.is_system {
                continue;
            }
            if message.is_user && passed_newest {
                return message.send_date;
            }
            passed_newest = true;
        }
        None
    }

    /// `{{allChatRange}}`: `0-<last index>`, empty for an empty chat.
    pub(super) fn all_chat_range(&self) -> String {
        match self.messages.len() {
            0 => String::new(),
            count => format!("0-{}", count - 1),
        }
    }
}

fn number_or_empty(value: Option<usize>) -> String {
    value.map_or_else(String::new, |value| value.to_string())
}
