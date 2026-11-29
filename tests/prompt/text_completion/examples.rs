//! The example dialogue as the prompt writes it, through the builder.

use taverne::prompt::build::text_completion::build::Source;
use taverne::prompt::build::text_completion::options::Kind;
use taverne::prompt::template::instruct::Names;

use super::Fixture;

fn examples(fixture: &Fixture) -> String {
    let prompt = fixture.prompt(Kind::Normal);
    prompt
        .parts
        .iter()
        .find(|part| part.source == Source::Examples)
        .map(|part| part.text.clone())
        .unwrap_or_default()
}

#[test]
fn without_instruct_mode_each_block_opens_with_the_separator() {
    let long = Fixture::read("long");
    let mut pinned = long;
    pinned.options.examples = taverne::prompt::build::text_completion::options::Examples::Pinned;
    assert_eq!(
        examples(&pinned),
        "***\nAda: Is the light ever off?\nBob: Not while I breathe.\n***\nAda: Tea?\nBob: Always. Two sugars.\n"
    );
}

#[test]
fn instruct_mode_wraps_each_turn_and_names_the_persona_when_forced() {
    let plain = Fixture::read("plain");
    assert_eq!(
        examples(&plain),
        "<|im_start|>user\nAda: Is the light ever off?<|im_end|>\n<|im_start|>assistant\nNot while I breathe.<|im_end|>\n\
         <|im_start|>user\nAda: Tea?<|im_end|>\n<|im_start|>assistant\nAlways. Two sugars.<|im_end|>\n"
    );
}

#[test]
fn names_always_names_both_speakers() {
    let mut plain = Fixture::read("plain");
    plain.options.instruct.as_mut().unwrap().names_behavior = Names::Always;
    assert!(
        examples(&plain).contains("<|im_start|>assistant\nBob: Not while I breathe.<|im_end|>\n")
    );
}

#[test]
fn names_none_names_nobody() {
    let mut plain = Fixture::read("plain");
    plain.options.instruct.as_mut().unwrap().names_behavior = Names::None;
    assert!(examples(&plain).contains("<|im_start|>user\nTea?<|im_end|>\n"));
}

#[test]
fn skipping_examples_keeps_the_blocks_as_written() {
    let mut plain = Fixture::read("plain");
    plain.options.instruct.as_mut().unwrap().skip_examples = true;
    assert_eq!(
        examples(&plain),
        "Ada: Is the light ever off?\nBob: Not while I breathe.\nAda: Tea?\nBob: Always. Two sugars.\n"
    );
}

#[test]
fn examples_without_a_start_marker_are_one_block() {
    let mut long = Fixture::read("long");
    long.card.mes_example = "{{user}}: Hello?\n{{char}}: Go away.".to_owned();
    long.options.examples = taverne::prompt::build::text_completion::options::Examples::Pinned;
    assert_eq!(examples(&long), "***\nAda: Hello?\nBob: Go away.\n");
}
