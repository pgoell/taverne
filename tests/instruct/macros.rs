use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::macros::engine::evaluate;
use taverne::prompt::template::instruct::Instruct;

use crate::{context, preset, report};

/// Every name of the instruct family, with the field of ChatML it reads.
/// `instructFirst...` and `instructLast...` read their own sequence when it is
/// set and the plain one when it is not, so the rows for ChatML, which sets
/// neither, show the plain sequence.
const CHATML: &[(&str, &str)] = &[
    ("{{instructInput}}", "<|im_start|>user"),
    ("{{instructUserPrefix}}", "<|im_start|>user"),
    ("{{instructUserSuffix}}", "<|im_end|>\n"),
    ("{{instructOutput}}", "<|im_start|>assistant"),
    ("{{instructAssistantPrefix}}", "<|im_start|>assistant"),
    ("{{instructAssistantSuffix}}", "<|im_end|>\n"),
    ("{{instructSeparator}}", "<|im_end|>\n"),
    ("{{instructSystemPrefix}}", "<|im_start|>system"),
    ("{{instructSystemSuffix}}", "<|im_end|>\n"),
    ("{{instructSystemInstructionPrefix}}", ""),
    ("{{instructFirstInput}}", "<|im_start|>user"),
    ("{{instructFirstUserPrefix}}", "<|im_start|>user"),
    ("{{instructLastInput}}", "<|im_start|>user"),
    ("{{instructLastUserPrefix}}", "<|im_start|>user"),
    ("{{instructFirstOutputPrefix}}", "<|im_start|>assistant"),
    ("{{instructFirstAssistantPrefix}}", "<|im_start|>assistant"),
    ("{{instructLastOutputPrefix}}", "<|im_start|>assistant"),
    ("{{instructLastAssistantPrefix}}", "<|im_start|>assistant"),
    ("{{instructStoryStringPrefix}}", "<|im_start|>system"),
    ("{{instructStoryStringSuffix}}", "<|im_end|>\n"),
    ("{{instructStop}}", "<|im_end|>"),
    ("{{instructUserFiller}}", ""),
];

fn check(rows: &[(&str, &str)], template: Option<Instruct>) {
    let context = taverne::prompt::macros::context::Context {
        instruct: template,
        ..context()
    };
    let wrong: Vec<String> = rows
        .iter()
        .filter_map(|&(input, want)| {
            let got = evaluate(input, &context, &mut Variables::default());
            (got != want).then(|| format!("  {input}\n  want {want:?}\n  got  {got:?}"))
        })
        .collect();
    report(wrong, rows.len());
}

#[test]
fn every_instruct_macro_reads_its_sequence() {
    check(CHATML, Some(preset("ChatML", "")));
}

#[test]
fn the_names_are_matched_ignoring_case() {
    check(
        &[
            ("{{INSTRUCTINPUT}}", "<|im_start|>user"),
            ("{{instructinput}}", "<|im_start|>user"),
        ],
        Some(preset("ChatML", "")),
    );
}

#[test]
fn instruct_mode_off_makes_every_one_of_them_empty() {
    let empty: Vec<(&str, &str)> = CHATML.iter().map(|&(input, _)| (input, "")).collect();
    check(&empty, None);
}

#[test]
fn the_first_and_last_sequences_win_when_they_are_set() {
    let template = preset(
        "ChatML",
        r#"{"first_input_sequence":"first in","last_input_sequence":"last in",
            "first_output_sequence":"first out","last_output_sequence":"last out"}"#,
    );
    check(
        &[
            ("{{instructFirstInput}}", "first in"),
            ("{{instructLastInput}}", "last in"),
            ("{{instructFirstOutputPrefix}}", "first out"),
            ("{{instructLastOutputPrefix}}", "last out"),
            ("{{instructInput}}", "<|im_start|>user"),
        ],
        Some(template),
    );
}

/// The engine makes one pass, so a macro inside a sequence comes back as it was
/// written. `Instruct::format` resolves the sequences it wraps a message in
/// itself.
#[test]
fn a_sequence_holding_a_macro_comes_back_unresolved() {
    let template = preset("ChatML", r#"{"input_sequence":"<|im_start|>{{user}}"}"#);
    check(
        &[("{{instructInput}}", "<|im_start|>{{user}}")],
        Some(template),
    );
}

#[test]
fn the_system_prompt_macros_read_the_system_prompt() {
    let set = taverne::prompt::macros::context::Context {
        system_prompt: Some("Be brief.".to_owned()),
        ..context()
    };
    let unset = context();
    for input in [
        "{{instructSystem}}",
        "{{instructSystemPrompt}}",
        "{{defaultSystemPrompt}}",
    ] {
        assert_eq!(
            evaluate(input, &set, &mut Variables::default()),
            "Be brief.",
            "{input}"
        );
        assert_eq!(
            evaluate(input, &unset, &mut Variables::default()),
            "",
            "{input} with none set"
        );
    }
}
