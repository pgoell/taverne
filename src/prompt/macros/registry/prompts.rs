use super::Def;
use super::Lookup;
use crate::prompt::template::instruct::Instruct;

/// The instruct, system prompt and context template sequences, which the legacy
/// engine took from `getInstructMacros` in a pass of their own, before it had
/// substituted anything else.
pub(super) const TEMPLATE: &[Def] = &[
    Def {
        names: &["instructStoryStringPrefix"],
        look_up: |call| sequence(call, |it| &it.story_string_prefix),
        ..Def::PLAIN
    },
    Def {
        names: &["instructStoryStringSuffix"],
        look_up: |call| sequence(call, |it| &it.story_string_suffix),
        ..Def::PLAIN
    },
    Def {
        names: &["instructUserPrefix", "instructInput"],
        look_up: |call| sequence(call, |it| &it.input_sequence),
        ..Def::PLAIN
    },
    Def {
        names: &["instructUserSuffix"],
        look_up: |call| sequence(call, |it| &it.input_suffix),
        ..Def::PLAIN
    },
    Def {
        names: &["instructAssistantPrefix", "instructOutput"],
        look_up: |call| sequence(call, |it| &it.output_sequence),
        ..Def::PLAIN
    },
    Def {
        names: &["instructAssistantSuffix", "instructSeparator"],
        look_up: |call| sequence(call, |it| &it.output_suffix),
        ..Def::PLAIN
    },
    Def {
        names: &["instructSystemPrefix"],
        look_up: |call| sequence(call, |it| &it.system_sequence),
        ..Def::PLAIN
    },
    Def {
        names: &["instructSystemSuffix"],
        look_up: |call| sequence(call, |it| &it.system_suffix),
        ..Def::PLAIN
    },
    Def {
        names: &["instructFirstAssistantPrefix", "instructFirstOutputPrefix"],
        look_up: |call| {
            sequence(call, |it| {
                or_else(&it.first_output_sequence, &it.output_sequence)
            })
        },
        ..Def::PLAIN
    },
    Def {
        names: &["instructLastAssistantPrefix", "instructLastOutputPrefix"],
        look_up: |call| {
            sequence(call, |it| {
                or_else(&it.last_output_sequence, &it.output_sequence)
            })
        },
        ..Def::PLAIN
    },
    Def {
        names: &["instructStop"],
        look_up: |call| sequence(call, |it| &it.stop_sequence),
        ..Def::PLAIN
    },
    Def {
        names: &["instructUserFiller"],
        look_up: |call| sequence(call, |it| &it.user_alignment_message),
        ..Def::PLAIN
    },
    Def {
        names: &["instructSystemInstructionPrefix"],
        look_up: |call| sequence(call, |it| &it.last_system_sequence),
        ..Def::PLAIN
    },
    Def {
        names: &["instructFirstUserPrefix", "instructFirstInput"],
        look_up: |call| {
            sequence(call, |it| {
                or_else(&it.first_input_sequence, &it.input_sequence)
            })
        },
        ..Def::PLAIN
    },
    Def {
        names: &["instructLastUserPrefix", "instructLastInput"],
        look_up: |call| {
            sequence(call, |it| {
                or_else(&it.last_input_sequence, &it.input_sequence)
            })
        },
        ..Def::PLAIN
    },
    Def {
        names: &[
            "defaultSystemPrompt",
            "instructSystem",
            "instructSystemPrompt",
        ],
        look_up: |call| Some(call.context.system_prompt.clone().unwrap_or_default()),
        ..Def::PLAIN
    },
    Def {
        names: &["systemPrompt"],
        look_up: system_prompt,
        ..Def::PLAIN
    },
    Def {
        names: &["exampleSeparator", "chatSeparator"],
        look_up: |call| Some(call.context.example_separator.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["chatStart"],
        look_up: |call| Some(call.context.chat_start.clone()),
        ..Def::PLAIN
    },
];

/// The prompt text the rest of SillyTavern registers at startup: the author's
/// notes of `authors-note.js`, the reasoning strings of `reasoning.js`, and the
/// values the three extensions SillyTavern ships register. The legacy engine
/// carried all of these in its env object.
pub(super) const REGISTERED: &[Def] = &[
    Def {
        names: &["authorsNote"],
        look_up: |call| Some(call.context.authors_note.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["charAuthorsNote"],
        look_up: |call| Some(call.context.char_authors_note.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["defaultAuthorsNote"],
        look_up: |call| Some(call.context.default_authors_note.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["reasoningPrefix"],
        look_up: |call| Some(call.context.reasoning_prefix.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["reasoningSuffix"],
        look_up: |call| Some(call.context.reasoning_suffix.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["reasoningSeparator"],
        look_up: |call| Some(call.context.reasoning_separator.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["charPrefix"],
        look_up: |call| Some(call.context.image_prefix.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["charNegativePrefix"],
        look_up: |call| Some(call.context.image_negative_prefix.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["defaultExpression"],
        look_up: |call| Some(call.context.default_expression.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["lastExpression"],
        look_up: |call| Some(call.context.last_expression.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["availableExpressions"],
        look_up: |call| Some(call.context.available_expressions.join(", ")),
        ..Def::PLAIN
    },
];

/// `{{systemPrompt}}`: the system prompt in force, which the card's own main
/// prompt replaces when the user asked for that.
fn system_prompt(call: &mut Lookup) -> Option<String> {
    let Some(content) = call.context.system_prompt.as_ref() else {
        return Some(String::new());
    };
    if call.context.prefer_char_prompt && !call.context.char_prompt.is_empty() {
        return Some(call.context.char_prompt.clone());
    }
    Some(content.clone())
}

/// One sequence of the instruct template, empty when instruct mode is off.
fn sequence(call: &Lookup, read: fn(&Instruct) -> &str) -> Option<String> {
    Some(
        call.context
            .instruct
            .as_ref()
            .map_or_else(String::new, |template| read(template).to_owned()),
    )
}

fn or_else<'a>(value: &'a str, fallback: &'a str) -> &'a str {
    if value.is_empty() { fallback } else { value }
}
