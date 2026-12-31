//! What shapes a chat completion request outside the preset's own prompts:
//! `oai_settings` of SillyTavern's `public/scripts/openai.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/openai.js>),
//! which a chat completion preset file carries beside its prompts, and the
//! `power_user` keys that reach this path. Every default is SillyTavern's.

use serde_json::{Map, Value};

use crate::prompt::build::context::Kind;
use crate::prompt::macros::context::Clock;
use crate::store::presets::chat_completion::Preset;

const NEW_CHAT: &str = "[Start a new Chat]";
const NEW_GROUP_CHAT: &str = "[Start a new group chat. Group members: {{group}}]";
const NEW_EXAMPLE_CHAT: &str = "[Example Chat]";
const IMPERSONATION: &str = "[Compose the next reply as {{user}}, matching {{user}}'s established voice and tone from the conversation above. Speak and act only for {{user}}; do not write dialogue or actions for {{char}}.]";
const CONTINUE_NUDGE: &str = "[Pick up directly from the end of your previous message without repeating text already written.]";
const GROUP_NUDGE: &str = "[Write the next reply only as {{char}}.]";
const WI_FORMAT: &str = "{0}";
const PERSONALITY_FORMAT: &str = "{{personality}}";
const SCENARIO_FORMAT: &str = "{{scenario}}";

/// Ten messages are five turns, the start of the history moving once in that
/// many.
const HISTORY_STEP: usize = 10;

/// `names_behavior`: how a chat message says who spoke it,
/// `character_names_behavior`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Names {
    /// `-1`: it does not.
    None,
    /// `0`: in a group, every message but the persona's opens with its
    /// speaker's name, and so does one sent under another character's name.
    #[default]
    Default,
    /// `1`: the request carries the name in the message's `name`.
    Completion,
    /// `2`: every message but the narrator's opens with its speaker's name.
    Content,
}

/// `custom_prompt_post_processing`: what SillyTavern's server does to the
/// messages before they leave, `postProcessPrompt` of
/// `src/prompt-converters.js`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Processing {
    /// `""`: the messages leave as built.
    #[default]
    None,
    /// `merge`: neighbours of one role become one message.
    Merge,
    /// `merge_tools`: the same, keeping tool calls.
    MergeTools,
    /// `semi`: merged, and a system message past the first becomes the
    /// user's.
    Semi,
    /// `semi_tools`: the same, keeping tool calls.
    SemiTools,
    /// `strict`: semi, and the user speaks first after the system prompt.
    Strict,
    /// `strict_tools`: the same, keeping tool calls.
    StrictTools,
    /// `single`: one user message holding everything.
    Single,
}

/// `reasoning_effort`, as the preset names it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Effort {
    /// The model decides.
    #[default]
    Auto,
    Min,
    Low,
    Medium,
    High,
    Max,
}

/// `verbosity`, as the preset names it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Verbosity {
    /// The model decides.
    #[default]
    Auto,
    Low,
    Medium,
    High,
}

/// One entry of a logit bias preset: a text, or a JSON list of token ids, and
/// what to add to each of its tokens' logits.
#[derive(Clone, Debug, PartialEq)]
pub struct Bias {
    pub text: String,
    pub value: f64,
}

/// The settings a chat completion request is shaped by, outside the preset's
/// own prompts.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// `wi_format`: the world info entries in a wrapper, `{0}` standing for
    /// them.
    pub wi_format: String,
    /// `scenario_format`: what the scenario marker holds, which reads the
    /// scenario through its own macro.
    pub scenario_format: String,
    /// `personality_format`, the same for the personality.
    pub personality_format: String,
    /// `new_chat_prompt`: the line that opens the chat history.
    pub new_chat_prompt: String,
    /// `new_group_chat_prompt`: the same line in a group chat.
    pub new_group_chat_prompt: String,
    /// `new_example_chat_prompt`: the line that opens one block of examples.
    pub new_example_chat_prompt: String,
    /// `impersonation_prompt`: the last message when the persona's turn is
    /// asked for.
    pub impersonation_prompt: String,
    /// `continue_nudge_prompt`: what follows the message to continue when it
    /// is not prefilled. `{{lastChatMessage}}` stands for that message.
    pub continue_nudge_prompt: String,
    /// `group_nudge_prompt`: the line after a group chat's history that says
    /// whose turn it is.
    pub group_nudge_prompt: String,
    /// `send_if_empty`: a message to send as the user when the character spoke
    /// last. Empty for none, which is the default.
    pub send_if_empty: String,
    /// `names_behavior`.
    pub names: Names,
    /// `squash_system_messages`: whether neighbouring system messages become
    /// one.
    pub squash_system_messages: bool,
    /// `continue_prefill`: whether continuing sends the message to continue
    /// as the request's last message rather than nudging the model.
    pub continue_prefill: bool,
    /// `assistant_prefill`: what the reply is made to start with.
    pub assistant_prefill: String,
    /// `assistant_impersonation`: the same, for the persona's turn.
    pub assistant_impersonation: String,
    /// `continue_postfix`: what goes between a continued message and its new
    /// text, unless the message already ends in a space.
    pub continue_postfix: String,
    /// `bias_preset_selected`: the logit bias preset to apply. The presets
    /// themselves sit in the settings file, so the caller looks it up there.
    pub bias_preset_selected: String,
    /// The entries of that logit bias preset.
    pub logit_bias: Vec<Bias>,
    /// `seed`: negative for none.
    pub seed: i64,
    /// `show_thoughts`: whether the reasoning comes back with the reply.
    pub show_thoughts: bool,
    pub reasoning_effort: Effort,
    pub verbosity: Verbosity,
    /// `enable_web_search`.
    pub enable_web_search: bool,
    /// `openrouter_middleout`: `None` for `auto`.
    pub middle_out: Option<bool>,
    pub processing: Processing,
    /// `power_user.prefer_character_prompt`: whether the card's system prompt
    /// may replace the preset's main prompt.
    pub prefer_character_prompt: bool,
    /// `power_user.prefer_character_jailbreak`: whether the card's
    /// post-history instructions may replace the preset's.
    pub prefer_character_jailbreak: bool,
    /// `power_user.collapse_newlines`: whether a run of newlines in a card
    /// field becomes one.
    pub collapse_newlines: bool,
    /// `power_user.pin_examples`: whether the dialogue examples are weighed
    /// against the budget before the chat history rather than after it.
    pub pin_examples: bool,
    /// How many messages the history is cut by at a time when it does not fit
    /// whole, so that its start, and the cached prefix up to it, stays put for
    /// many turns. Taverne's own; 1 cuts as SillyTavern does. Where stepping
    /// would cut every message, the history is cut as SillyTavern cuts it.
    pub history_step: usize,
    /// `function_calling`: whether the model is offered tools, and the chat's
    /// tool calls go back to it.
    pub function_calling: bool,
    /// Keeps the cached prefix stable across turns by clamping absolute
    /// preset injections to depth 0 and pinning examples ahead of history.
    pub stabilize_prefix: bool,
    /// Pinned clock and random seed used for prompts before `chatHistory`
    /// while a provider cache entry stays warm.
    pub prefix_seed: Option<(Clock, u64)>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            wi_format: WI_FORMAT.to_owned(),
            scenario_format: SCENARIO_FORMAT.to_owned(),
            personality_format: PERSONALITY_FORMAT.to_owned(),
            new_chat_prompt: NEW_CHAT.to_owned(),
            new_group_chat_prompt: NEW_GROUP_CHAT.to_owned(),
            new_example_chat_prompt: NEW_EXAMPLE_CHAT.to_owned(),
            impersonation_prompt: IMPERSONATION.to_owned(),
            continue_nudge_prompt: CONTINUE_NUDGE.to_owned(),
            group_nudge_prompt: GROUP_NUDGE.to_owned(),
            send_if_empty: String::new(),
            names: Names::Default,
            squash_system_messages: false,
            continue_prefill: false,
            assistant_prefill: String::new(),
            assistant_impersonation: String::new(),
            continue_postfix: " ".to_owned(),
            bias_preset_selected: String::new(),
            logit_bias: Vec::new(),
            seed: -1,
            show_thoughts: true,
            reasoning_effort: Effort::Auto,
            verbosity: Verbosity::Auto,
            enable_web_search: false,
            middle_out: Some(true),
            processing: Processing::None,
            prefer_character_prompt: true,
            prefer_character_jailbreak: true,
            collapse_newlines: false,
            pin_examples: false,
            history_step: HISTORY_STEP,
            function_calling: false,
            stabilize_prefix: false,
            prefix_seed: None,
        }
    }
}

impl Settings {
    /// The settings a preset file carries, each key it lacks or types wrongly
    /// at its default. The `power_user` keys and the logit bias entries are
    /// not the preset's, so they stay at their defaults for the caller to
    /// fill.
    pub fn from_preset(preset: &Preset) -> Self {
        let keys = &preset.unknown;
        let fallback = Self::default();
        let text = |key: &str, default: &str| -> String {
            keys.get(key)
                .and_then(Value::as_str)
                .unwrap_or(default)
                .to_owned()
        };
        Self {
            wi_format: text("wi_format", &fallback.wi_format),
            scenario_format: text("scenario_format", &fallback.scenario_format),
            personality_format: text("personality_format", &fallback.personality_format),
            new_chat_prompt: text("new_chat_prompt", &fallback.new_chat_prompt),
            new_group_chat_prompt: text("new_group_chat_prompt", &fallback.new_group_chat_prompt),
            new_example_chat_prompt: text(
                "new_example_chat_prompt",
                &fallback.new_example_chat_prompt,
            ),
            impersonation_prompt: text("impersonation_prompt", &fallback.impersonation_prompt),
            continue_nudge_prompt: text("continue_nudge_prompt", &fallback.continue_nudge_prompt),
            group_nudge_prompt: text("group_nudge_prompt", &fallback.group_nudge_prompt),
            send_if_empty: text("send_if_empty", &fallback.send_if_empty),
            names: names(keys),
            squash_system_messages: flag(keys, "squash_system_messages"),
            continue_prefill: flag(keys, "continue_prefill"),
            assistant_prefill: text("assistant_prefill", ""),
            assistant_impersonation: text("assistant_impersonation", ""),
            continue_postfix: text("continue_postfix", &fallback.continue_postfix),
            bias_preset_selected: text("bias_preset_selected", ""),
            seed: keys.get("seed").and_then(Value::as_i64).unwrap_or(-1),
            show_thoughts: keys
                .get("show_thoughts")
                .and_then(Value::as_bool)
                .unwrap_or(fallback.show_thoughts),
            reasoning_effort: effort(&text("reasoning_effort", "")),
            verbosity: verbosity(&text("verbosity", "")),
            enable_web_search: flag(keys, "enable_web_search"),
            middle_out: middle_out(&text("openrouter_middleout", "on")),
            processing: processing(&text("custom_prompt_post_processing", "")),
            function_calling: flag(keys, "function_calling"),
            ..fallback
        }
    }
}

impl Settings {
    /// The prefill a turn of `kind` makes the reply start with, its macros
    /// unresolved. A quiet turn takes none, and neither does a continue that
    /// sends the message to continue last, which carries the prefill itself.
    pub fn prefill(&self, kind: Kind<'_>) -> Option<&str> {
        match kind {
            Kind::Impersonate => Some(&self.assistant_impersonation),
            Kind::Continue if self.continue_prefill => None,
            Kind::Quiet(_) => None,
            Kind::Normal | Kind::Continue => Some(&self.assistant_prefill),
        }
    }
}

fn flag(keys: &Map<String, Value>, key: &str) -> bool {
    keys.get(key).and_then(Value::as_bool).unwrap_or_default()
}

fn names(keys: &Map<String, Value>) -> Names {
    match keys.get("names_behavior").and_then(Value::as_i64) {
        Some(-1) => Names::None,
        Some(1) => Names::Completion,
        Some(2) => Names::Content,
        _ => Names::Default,
    }
}

/// `claude` is the name `merge` had before, which SillyTavern's own settings
/// migration still turns into `merge`.
fn processing(name: &str) -> Processing {
    match name {
        "merge" | "claude" => Processing::Merge,
        "merge_tools" => Processing::MergeTools,
        "semi" => Processing::Semi,
        "semi_tools" => Processing::SemiTools,
        "strict" => Processing::Strict,
        "strict_tools" => Processing::StrictTools,
        "single" => Processing::Single,
        _ => Processing::None,
    }
}

fn effort(name: &str) -> Effort {
    match name {
        "min" => Effort::Min,
        "low" => Effort::Low,
        "medium" => Effort::Medium,
        "high" => Effort::High,
        "max" => Effort::Max,
        _ => Effort::Auto,
    }
}

fn verbosity(name: &str) -> Verbosity {
    match name {
        "low" => Verbosity::Low,
        "medium" => Verbosity::Medium,
        "high" => Verbosity::High,
        _ => Verbosity::Auto,
    }
}

fn middle_out(name: &str) -> Option<bool> {
    match name {
        "off" => Some(false),
        "auto" => None,
        _ => Some(true),
    }
}
