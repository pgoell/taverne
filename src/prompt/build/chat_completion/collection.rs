//! The prompts of a request, in the order the preset puts them, with the
//! markers filled and the card's overrides applied.
//!
//! Follows `getPromptCollection` and `preparePrompt` of SillyTavern's
//! `public/scripts/PromptManager.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/PromptManager.js>)
//! and `preparePromptsForChatCompletion` of `public/scripts/openai.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/openai.js>).

use super::Request;
use super::message::{GROUP_NUDGE, Role};
use super::settings::Settings;
use crate::prompt::injection::prompts::{AUTHORS_NOTE, Place};
use crate::prompt::injection::summary::{self, MEMORY};
use crate::prompt::injection::vectors::recall;
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::engine::evaluate;
use crate::prompt::world_info::activation::Active;
use crate::store::presets::chat_completion::Prompt;
use crate::store::settings::personas::Position;

/// The prompt the card's own system prompt replaces.
pub(super) const MAIN: &str = "main";

/// The prompt the card's post-history instructions replace.
pub(super) const JAILBREAK: &str = "jailbreak";

/// The macro that reads the text a card's prompt replaces.
const ORIGINAL: &str = "original";

/// The prompt that asks for the persona's turn.
pub(super) const IMPERSONATE: &str = "impersonate";

/// The author's note's own entry, which is not a prompt of the preset.
pub(super) const AUTHORS_NOTE_PROMPT: &str = "authorsNote";

/// The extension prompts that go above or below the main prompt when their
/// place is in the prompt, in the order `populateChatCompletion` inserts
/// them: the summary, the author's note, chat memory and the Data Bank's
/// chunks.
pub(super) const BESIDE_MAIN: [&str; 4] = [
    summary::IDENTIFIER,
    AUTHORS_NOTE_PROMPT,
    recall::PROMPTS[0].0,
    recall::PROMPTS[1].0,
];

/// `DEFAULT_ORDER` of `PromptManager.js`, the order group the extension
/// prompts join.
pub(super) const DEFAULT_ORDER: i64 = 100;

/// Where a relative extension prompt goes against the main prompt, which is
/// what `getPromptPosition` answers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Beside {
    Start,
    End,
}

/// One prompt of the request, prepared: its macros resolved, and its role and
/// depth read from the preset.
pub(super) struct Entry {
    pub(super) identifier: String,
    pub(super) role: Role,
    pub(super) text: String,
    /// Whether it goes in among the messages rather than where the order puts
    /// it, `INJECTION_POSITION.ABSOLUTE`.
    pub(super) absolute: bool,
    pub(super) depth: i64,
    pub(super) order: i64,
    /// Whether the preset forbids the card's own prompt from replacing it.
    pub(super) forbids_overrides: bool,
    /// Whether the order list turns it off. A marker that the order list does
    /// not carry at all is not off, and goes in at the end.
    pub(super) disabled: bool,
    /// Whether `populateChatCompletion` adds it in the pass over the user's
    /// own prompts. A prompt `preparePromptsForChatCompletion` appends is
    /// never in it, because that pass takes only a prompt whose
    /// `system_prompt` is exactly `false` and an appended one leaves the flag
    /// unset.
    pub(super) in_user_pass: bool,
    /// Where it goes against the main prompt, for the author's note.
    pub(super) beside_main: Option<Beside>,
}

/// The prompts of the request, in order.
pub(super) struct Collection {
    entries: Vec<Entry>,
}

impl Collection {
    /// Prepares every prompt the request sends, in the order the preset's
    /// order list puts them, with the ones that list does not carry appended.
    ///
    /// `fields` is the context with the card's fields already resolved, which
    /// [`resolved_fields`] makes, so that every prompt reads the same values
    /// SillyTavern's `getCharacterCardFields` hands the whole turn.
    pub(super) fn prepare(
        request: &Request<'_>,
        prefix_fields: &Context,
        fields: &Context,
        variables: &mut Variables,
    ) -> Self {
        let preset = request.preset;
        let history_at = preset
            .order()
            .iter()
            .position(|entry| entry.identifier == super::CHAT_HISTORY);
        let mut entries = Vec::new();
        for (position, ordered) in preset.order().iter().enumerate() {
            let Some(prompt) = preset.prompt(&ordered.identifier) else {
                continue;
            };
            let before_history =
                history_at.is_none_or(|at| position < at) && prompt.injection_position != 1;
            let eval_fields = if before_history {
                prefix_fields
            } else {
                fields
            };
            if ordered.enabled {
                entries.push(Entry::of(prompt, &prompt.content, eval_fields, variables));
            } else if ordered.identifier == MAIN {
                entries.push(Entry {
                    disabled: true,
                    ..Entry::of(prompt, "", eval_fields, variables)
                });
            }
        }
        for (identifier, role, text, beside) in markers(request, prefix_fields, fields, variables) {
            let prepared = Entry {
                text,
                beside_main: beside,
                ..Entry::marker(identifier, role, request)
            };
            match entries
                .iter()
                .position(|entry| entry.identifier == identifier)
            {
                Some(at) => entries[at] = prepared,
                None => entries.push(prepared),
            }
        }
        if request.settings.stabilize_prefix {
            for entry in &mut entries {
                if entry.absolute && entry.depth > 0 {
                    entry.depth = 0;
                }
            }
        }
        let mut collection = Self { entries };
        let settings = request.settings;
        if settings.prefer_character_prompt {
            collection.override_with(MAIN, &prefix_fields.char_prompt);
        }
        if settings.prefer_character_jailbreak {
            collection.override_with(JAILBREAK, &fields.char_instruction);
        }
        collection
    }

    /// Whether dialogue examples sit before chat history in this preset.
    pub(super) fn examples_before_history(&self) -> bool {
        self.index(super::DIALOGUE_EXAMPLES)
            .zip(self.index(super::CHAT_HISTORY))
            .is_some_and(|(examples, history)| examples < history)
    }

    /// Where `identifier` stands, or `None` when the request sends no such
    /// prompt.
    pub(super) fn index(&self, identifier: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.identifier == identifier)
    }

    pub(super) fn at(&self, index: usize) -> &Entry {
        &self.entries[index]
    }

    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    /// The identifiers `populateChatCompletion`'s pass over the user's own
    /// prompts adds, in the order they stand in.
    pub(super) fn user_pass(&self) -> Vec<String> {
        self.entries
            .iter()
            .filter(|entry| entry.in_user_pass && !entry.absolute)
            .map(|entry| entry.identifier.clone())
            .collect()
    }

    /// The prompts that go in among the messages, in the order they stand in.
    pub(super) fn absolute(&self) -> Vec<&Entry> {
        self.entries.iter().filter(|entry| entry.absolute).collect()
    }

    /// Replaces a prompt's text with the card's own, as the card's system
    /// prompt replaces the main prompt and its post-history instructions
    /// replace the jailbreak. A prompt the preset forbids overriding, one the
    /// order list turns off, and an override with no text leave it alone.
    ///
    /// `override_text` is resolved already but for `{{original}}`, which reads
    /// the text it replaces.
    fn override_with(&mut self, identifier: &str, override_text: &str) {
        if override_text.is_empty() {
            return;
        }
        let Some(at) = self.index(identifier) else {
            return;
        };
        let entry = &self.entries[at];
        if entry.disabled || entry.forbids_overrides {
            return;
        }
        self.entries[at].text = fill_original(override_text, &entry.text);
    }
}

/// `text` with `original` in place of its first `{{original}}` and nothing in
/// place of any other, as the macro answers once.
fn fill_original(text: &str, mut original: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("{{") {
        let inner = rest[at + 2..].trim_start();
        let after = inner
            .get(..ORIGINAL.len())
            .filter(|name| name.eq_ignore_ascii_case(ORIGINAL))
            .and_then(|_| inner[ORIGINAL.len()..].trim_start().strip_prefix("}}"));
        if let Some(after) = after {
            out.push_str(&rest[..at]);
            out.push_str(std::mem::take(&mut original));
            rest = after;
        } else {
            out.push_str(&rest[..=at]);
            rest = &rest[at + 1..];
        }
    }
    out.push_str(rest);
    out
}

impl Entry {
    /// A prompt of the preset, with `content` evaluated in its place so that
    /// a disabled main prompt can be prepared with no text at all, as
    /// `getPromptCollection` prepares it.
    fn of(prompt: &Prompt, content: &str, fields: &Context, variables: &mut Variables) -> Self {
        let absolute = prompt.injection_position == 1;
        Self {
            identifier: prompt.identifier.clone(),
            role: Role::of_name(&prompt.role),
            text: evaluate(content, fields, variables),
            absolute,
            depth: prompt.injection_depth,
            order: prompt.injection_order,
            forbids_overrides: prompt.forbid_overrides,
            disabled: false,
            in_user_pass: !prompt.system_prompt && !absolute,
            beside_main: None,
        }
    }

    /// A marker or the author's note. Its role, depth and order come from the
    /// preset's prompt of that identifier when the request sends one, as
    /// `preparePromptsForChatCompletion` reads them off the collection; from
    /// nothing otherwise, which leaves it relative and at the default order.
    fn marker(identifier: &'static str, role: Role, request: &Request<'_>) -> Self {
        let ordered = request
            .preset
            .order()
            .iter()
            .find(|entry| entry.identifier == identifier);
        let prompt = ordered
            .filter(|entry| entry.enabled)
            .and_then(|entry| request.preset.prompt(&entry.identifier));
        Self {
            identifier: identifier.to_owned(),
            role: prompt.map_or(role, |prompt| Role::of_name(&prompt.role)),
            text: String::new(),
            absolute: prompt.is_some_and(|prompt| prompt.injection_position == 1),
            depth: prompt.map_or(0, |prompt| prompt.injection_depth),
            order: prompt.map_or(DEFAULT_ORDER, |prompt| prompt.injection_order),
            forbids_overrides: false,
            disabled: ordered.is_some_and(|entry| !entry.enabled),
            in_user_pass: false,
            beside_main: None,
        }
    }
}

/// Returns `(prefix_fields, live_fields)`, resolving pre-history card fields
/// once with the pinned seed (when set) and `char_instruction` once with the
/// live context so macro side effects run only once per turn.
pub(super) fn resolved_pair(
    request: &Request<'_>,
    variables: &mut Variables,
) -> (Context, Context) {
    let collapse = request.settings.collapse_newlines;
    let Some((clock, random_seed)) = request.settings.prefix_seed else {
        let fields = resolved_fields(request.context, collapse, variables);
        return (fields.clone(), fields);
    };
    let pinned = Context {
        clock,
        random_seed,
        ..request.context.clone()
    };
    let mut pre = |text: &str| base_chat_replace(text, &pinned, collapse, variables);
    let persona = pre(&pinned.persona);
    let char_prompt = pre(&pinned.char_prompt);
    let description = pre(&pinned.description);
    let personality = pre(&pinned.personality);
    let scenario = pre(&pinned.scenario);
    let mes_examples = pre(&pinned.mes_examples);
    let char_instruction = base_chat_replace(
        &request.context.char_instruction,
        request.context,
        collapse,
        variables,
    );
    let prefix_fields = Context {
        persona,
        char_prompt,
        char_instruction,
        description,
        personality,
        scenario,
        mes_examples,
        ..pinned
    };
    let live_fields = Context {
        clock: request.context.clock,
        random_seed: request.context.random_seed,
        ..prefix_fields.clone()
    };
    (prefix_fields, live_fields)
}

/// The context with every card field resolved as `baseChatReplace` resolves
/// it: its macros run, its newlines collapsed when the settings ask, and every
/// `\r` dropped. SillyTavern resolves these once per turn and every prompt
/// then reads the same values, so a builder does the same.
pub(super) fn resolved_fields(
    context: &Context,
    collapse_newlines: bool,
    variables: &mut Variables,
) -> Context {
    let mut field = |text: &str| base_chat_replace(text, context, collapse_newlines, variables);
    Context {
        persona: field(&context.persona),
        char_prompt: field(&context.char_prompt),
        char_instruction: field(&context.char_instruction),
        description: field(&context.description),
        personality: field(&context.personality),
        scenario: field(&context.scenario),
        mes_examples: field(&context.mes_examples),
        ..context.clone()
    }
}

fn base_chat_replace(
    text: &str,
    context: &Context,
    collapse_newlines: bool,
    variables: &mut Variables,
) -> String {
    if text.is_empty() {
        return String::new();
    }
    let resolved = evaluate(text, context, variables);
    let collapsed = if collapse_newlines {
        collapse(&resolved)
    } else {
        resolved
    };
    collapsed.replace('\r', "")
}

/// `collapseNewlines` of `public/scripts/utils.js`: a run of newlines becomes
/// one.
fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_was_newline = false;
    for letter in text.chars() {
        if letter == '\n' && last_was_newline {
            continue;
        }
        last_was_newline = letter == '\n';
        out.push(letter);
    }
    out
}

/// The prompts `preparePromptsForChatCompletion` builds from the character,
/// the world info, the author's note and the persona, in the order it pushes
/// them, which is the order they are appended in when the preset's order list
/// does not carry them.
fn markers(
    request: &Request<'_>,
    prefix_fields: &Context,
    fields: &Context,
    variables: &mut Variables,
) -> Vec<(&'static str, Role, String, Option<Beside>)> {
    let settings = request.settings;
    let mut out: Vec<(&'static str, Role, String, Option<Beside>)> = Vec::new();
    let mut system = |identifier, text| out.push((identifier, Role::System, text, None));
    let found = request.world_info;
    for (identifier, entries) in [
        ("worldInfoBefore", found.map(|found| &found.before)),
        ("worldInfoAfter", found.map(|found| &found.after)),
    ] {
        let text = joined(entries.map(Vec::as_slice));
        system(
            identifier,
            world_info(&text, settings, prefix_fields, variables),
        );
    }
    system("charDescription", prefix_fields.description.clone());
    for (identifier, field, format) in [
        (
            "charPersonality",
            &prefix_fields.personality,
            &settings.personality_format,
        ),
        (
            "scenario",
            &prefix_fields.scenario,
            &settings.scenario_format,
        ),
    ] {
        system(
            identifier,
            formatted(field, format, prefix_fields, variables),
        );
    }
    for (identifier, prompt) in [
        (IMPERSONATE, &settings.impersonation_prompt),
        (GROUP_NUDGE, &settings.group_nudge_prompt),
    ] {
        system(identifier, evaluate(prompt, fields, variables));
    }
    for (identifier, key, context) in [
        (summary::IDENTIFIER, MEMORY, fields),
        (AUTHORS_NOTE_PROMPT, AUTHORS_NOTE, prefix_fields),
        (recall::PROMPTS[0].0, recall::PROMPTS[0].1, fields),
        (recall::PROMPTS[1].0, recall::PROMPTS[1].1, fields),
    ] {
        if let Some(prompt) = request.injections.get(key)
            && let Some(beside) = beside_main(prompt.place)
        {
            out.push((
                identifier,
                Role::of_injected(prompt.role),
                evaluate(&prompt.text, context, variables),
                Some(beside),
            ));
        }
    }
    if request.persona_at == Position::InPrompt && !prefix_fields.persona.is_empty() {
        out.push((
            "personaDescription",
            Role::System,
            prefix_fields.persona.clone(),
            None,
        ));
    }
    out
}

/// `formatWorldInfo`: the entries, whose macros the activation resolved, in
/// the settings' `wi_format`, which stands in for `stringFormat`'s one `{0}`.
/// A format of whitespace alone, and no entries at all, leave the text as it
/// is.
fn world_info(
    text: &str,
    settings: &Settings,
    fields: &Context,
    variables: &mut Variables,
) -> String {
    if text.is_empty() || settings.wi_format.trim().is_empty() {
        return text.to_owned();
    }
    evaluate(&settings.wi_format, fields, variables).replace("{0}", text)
}

/// A field in its format, as `preparePromptsForChatCompletion` wraps the
/// personality and the scenario: the format resolved, which is where its own
/// `{{personality}}` or `{{scenario}}` reads the field from the context. A
/// field with no text, or no format at all, goes in as it is.
fn formatted(field: &str, format: &str, fields: &Context, variables: &mut Variables) -> String {
    if field.is_empty() || format.is_empty() {
        return field.to_owned();
    }
    evaluate(format, fields, variables)
}

fn joined(entries: Option<&[Active]>) -> String {
    entries
        .unwrap_or_default()
        .iter()
        .map(|entry| entry.content.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn beside_main(place: Place) -> Option<Beside> {
    match place {
        Place::BeforePrompt => Some(Beside::Start),
        Place::InPrompt => Some(Beside::End),
        _ => None,
    }
}
