//! A quiet turn, as `Generate('quiet')` with `generateQuietPrompt`'s defaults
//! writes it: the instruction after the chat, answered by no speaker, and a
//! reply nobody trims to a whole sentence.

use taverne::prompt::build::context::Kind;
use taverne::prompt::build::text_completion::reply::clean;
use taverne::prompt::macros::context::variables::Variables;

use super::{Fixture, read};

const ASKED: &str = "Sum up what {{char}} told {{user}} in one line.";

#[test]
fn in_instruct_mode_the_instruction_is_a_system_message_and_the_reply_opens_unnamed() {
    let plain = Fixture::read("plain");
    let normal = read("golden/plain/normal.txt");
    let chat = normal
        .strip_suffix("\n<|im_start|>assistant\n")
        .expect("the reply sequence ends the normal prompt");

    let prompt = plain.prompt(Kind::Quiet(ASKED));

    assert_eq!(
        prompt.text,
        format!(
            "{chat}\n<|im_start|>system\nSum up what Bob told Ada in one line.<|im_end|>\n<|im_start|>assistant\n"
        )
    );
    assert_eq!(prompt.stops, plain.prompt(Kind::Normal).stops);
}

#[test]
fn without_instruct_mode_the_instruction_goes_on_its_own_line_and_no_name_follows() {
    let mut long = Fixture::read("long");
    long.options.user_prompt_bias.clear();

    let prompt = long.prompt(Kind::Quiet(ASKED));

    assert!(
        prompt
            .text
            .ends_with("\nAda: And after all that?\nSum up what Bob told Ada in one line."),
        "{:?}",
        &prompt.text[prompt.text.len() - 80..]
    );
}

#[test]
fn start_reply_with_still_follows_the_instruction() {
    let long = Fixture::read("long");

    let prompt = long.prompt(Kind::Quiet(ASKED));

    assert!(
        prompt
            .text
            .ends_with("\nSum up what Bob told Ada in one line. *Bob sighs.*"),
        "{:?}",
        &prompt.text[prompt.text.len() - 60..]
    );
}

#[test]
fn a_quiet_reply_keeps_its_unfinished_sentence() {
    let mut plain = Fixture::read("plain");
    plain.options.trim_sentences = true;
    let context = plain.context();
    let reply = "Bob got a letter. He has not opened";
    let cleaned = |kind| {
        clean(
            reply,
            &plain.options,
            &context,
            &mut Variables::default(),
            kind,
            &[],
            None,
        )
    };

    assert_eq!(cleaned(Kind::Quiet(ASKED)), reply);
    assert_eq!(cleaned(Kind::Normal), "Bob got a letter.");
}
