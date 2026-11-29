/// The two stores the `{{setvar}}` family reads and writes.
pub mod variables;

use crate::prompt::template::instruct::Instruct;

/// A chat message, holding the fields the macros read from SillyTavern's
/// message objects.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Message {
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

/// Everything the macros can look up. The prompt builder fills it, so the
/// engine itself reads no files and no global state.
///
/// Every field is a name SillyTavern's `MacroEnv` carries, so filling it is a
/// copy rather than a decision. A field left empty makes its macro expand to
/// the empty string, which is what SillyTavern does for a missing value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Context {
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
    /// `{{charInstruction}}`, `{{charJailbreak}}`: the card's post-history
    /// instructions.
    pub char_instruction: String,
    /// `{{charVersion}}`, `{{version}}`, `{{char_version}}`.
    pub char_version: String,
    /// `{{input}}`: what the user has typed and not yet sent.
    pub input: String,
    /// `{{model}}`: the model that will answer.
    pub model: String,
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
    /// The chat, oldest message first.
    pub messages: Vec<Message>,
    /// `{{firstIncludedMessageId}}`: the chat metadata's
    /// `lastInContextMessageId`, the first message the context still holds.
    pub first_included_message_id: Option<usize>,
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
