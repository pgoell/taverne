//! Each clean-up option on its own, with the persona Ada and the character
//! Bob of the `plain` fixture, whose ChatML template is in force.

use taverne::prompt::build::context::Kind;
use taverne::prompt::build::text_completion::options::Options;
use taverne::prompt::build::text_completion::reply::{clean, trim_to_end_sentence};
use taverne::prompt::macros::context::variables::Variables;

use super::Fixture;

fn cleaned(reply: &str, kind: Kind, tweak: impl FnOnce(&mut Options)) -> String {
    let mut plain = Fixture::read("plain");
    plain
        .options
        .instruct
        .as_mut()
        .unwrap()
        .sequences_as_stop_strings = false;
    plain.options.trim_spaces = false;
    tweak(&mut plain.options);
    let context = plain.context();
    let stops = ["\nAda:".to_owned(), "<|im_end|>".to_owned()];
    clean(
        reply,
        &plain.options,
        &context,
        &mut Variables::default(),
        kind,
        &stops,
        None,
    )
}

fn plainly(reply: &str) -> String {
    cleaned(reply, Kind::Normal, |_| {})
}

#[test]
fn start_reply_with_goes_in_front_of_a_reply() {
    let set = |options: &mut Options| options.user_prompt_bias = "{{char}} nods. ".to_owned();
    assert_eq!(cleaned("Yes.", Kind::Normal, set), "Bob nods. Yes.");
    assert_eq!(cleaned("Yes.", Kind::Continue, set), "Yes.");
    assert_eq!(cleaned("Yes.", Kind::Impersonate, set), "Yes.");
}

#[test]
fn a_reply_ending_in_the_start_of_a_stop_string_loses_it() {
    assert_eq!(plainly("Fine.<|im_"), "Fine.");
    assert_eq!(plainly("Fine.\nAd"), "Fine.");
    assert_eq!(
        plainly("Fine.\n"),
        "Fine.",
        "a newline starts the persona's stop string"
    );
}

#[test]
fn collapsing_newlines_applies_to_the_reply() {
    assert_eq!(plainly("One.\n\n\nTwo."), "One.\n\n\nTwo.");
    let collapsed = cleaned("One.\n\n\nTwo.", Kind::Normal, |options| {
        options.collapse_newlines = true;
    });
    assert_eq!(collapsed, "One.\nTwo.");
}

#[test]
fn spaces_at_the_end_of_each_line_go() {
    assert_eq!(plainly("One.  \nTwo.\t\nThree. "), "One.\nTwo.\nThree.");
}

#[test]
fn a_reply_that_writes_the_other_side_is_cut() {
    assert_eq!(plainly("Ada: hello"), "");
    assert_eq!(plainly("Sure.\nAda: and then"), "Sure.");
    let shown = cleaned("Sure.\nAda: and then", Kind::Normal, |options| {
        options.allow_name1_display = true;
    });
    assert_eq!(shown, "Sure.\nAda: and then");
    assert_eq!(cleaned("Bob: no", Kind::Impersonate, |_| {}), "");
}

#[test]
fn end_of_text_ends_the_reply() {
    assert_eq!(plainly("Done.<|endoftext|>more"), "Done.");
}

#[test]
fn the_instruct_stop_and_input_sequences_end_the_reply() {
    assert_eq!(plainly("Done.<|im_end|>\nmore"), "Done.");
    assert_eq!(plainly("Done.\n<|im_start|>user\nmore"), "Done.\n");
}

#[test]
fn leaked_reply_sequences_go_when_they_are_stop_strings() {
    let leaked = "Done.<|im_start|>assistant again";
    assert_eq!(plainly(leaked), leaked);
    let removed = cleaned(leaked, Kind::Normal, |options| {
        options.instruct.as_mut().unwrap().sequences_as_stop_strings = true;
    });
    assert_eq!(removed, "Done. again");
}

#[test]
fn the_characters_name_leaves_every_line_unless_it_may_show() {
    assert_eq!(plainly("Bob: Hi.\nBob:  Again."), "Hi.\nAgain.");
    let shown = cleaned("Bob: Hi.", Kind::Normal, |options| {
        options.allow_name2_display = true;
    });
    assert_eq!(shown, "Bob: Hi.");
}

#[test]
fn an_impersonation_loses_the_personas_name_and_outer_spaces() {
    assert_eq!(
        cleaned("Ada:  Me again.  ", Kind::Impersonate, |_| {}),
        "Me again."
    );
    let shown = cleaned("Ada: Me.", Kind::Impersonate, |options| {
        options.allow_name1_display = true;
    });
    assert_eq!(shown, "Ada: Me.");
}

#[test]
fn trimming_sentences_cuts_back_to_the_last_whole_one() {
    let trim = |options: &mut Options| options.trim_sentences = true;
    assert_eq!(cleaned("One. Two and", Kind::Normal, trim), "One.");
    assert_eq!(trim_to_end_sentence("He said \"hi\" and"), "He said \"hi\"");
    assert_eq!(trim_to_end_sentence("A smile 😊 and"), "A smile 😊");
    assert_eq!(trim_to_end_sentence("Wait *"), "Wait");
    assert_eq!(trim_to_end_sentence("no end at all  "), "no end at all");
    assert_eq!(trim_to_end_sentence("終わり。続き"), "終わり。");
}

#[test]
fn trimming_spaces_takes_both_ends() {
    assert_eq!(plainly("  Hi.  "), "  Hi.");
    let trimmed = cleaned("  Hi.  ", Kind::Normal, |options| {
        options.trim_spaces = true
    });
    assert_eq!(trimmed, "Hi.");
}
