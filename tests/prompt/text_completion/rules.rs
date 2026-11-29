//! The builder's rules one at a time, on the recorded fixtures with one
//! option changed.

use serde_json::{Map, json};
use taverne::prompt::build::context::Kind;
use taverne::prompt::build::text_completion::build::Source;
use taverne::prompt::build::text_completion::options::Examples;
use taverne::prompt::build::text_completion::reply::stops;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::macros::engine::evaluate;
use taverne::prompt::template::context::preset::Position;

use super::Fixture;

#[test]
fn examples_that_do_not_fit_are_cut_oldest_last() {
    let long = Fixture::read("long");
    let prompt = long.prompt(Kind::Normal);
    assert!(prompt.text.contains("Is the light ever off?"));
    assert!(!prompt.text.contains("Two sugars"));
}

#[test]
fn pinned_examples_stay_whatever_room_they_take() {
    let mut long = Fixture::read("long");
    let fitted = long.prompt(Kind::Normal);
    long.options.examples = Examples::Pinned;
    let pinned = long.prompt(Kind::Normal);
    assert!(pinned.text.contains("Two sugars"));
    let kept = |prompt: &taverne::prompt::build::text_completion::build::Prompt| {
        prompt
            .parts
            .iter()
            .filter(|part| matches!(part.source, Source::Chat(_)))
            .count()
    };
    assert!(kept(&pinned) < kept(&fitted), "the chat gives up the room");
}

#[test]
fn stripped_examples_leave_the_prompt() {
    let mut plain = Fixture::read("plain");
    plain.options.examples = Examples::Stripped;
    let prompt = plain.prompt(Kind::Normal);
    assert!(!prompt.text.contains("Two sugars"));
    assert!(
        !prompt
            .parts
            .iter()
            .any(|part| part.source == Source::Examples)
    );
}

#[test]
fn an_instruct_reply_prefix_carries_start_reply_with() {
    let mut plain = Fixture::read("plain");
    plain.options.user_prompt_bias = "Well, {{user}},".to_owned();
    let prompt = plain.prompt(Kind::Normal);
    assert!(
        prompt.text.ends_with("<|im_start|>assistant\nWell, Ada,\n"),
        "{:?}",
        &prompt.text[prompt.text.len() - 40..]
    );
}

#[test]
fn start_reply_with_does_not_open_an_impersonation() {
    let mut plain = Fixture::read("plain");
    plain.options.user_prompt_bias = "Well,".to_owned();
    let prompt = plain.prompt(Kind::Impersonate);
    assert!(prompt.text.ends_with("<|im_start|>user\n"));
}

#[test]
fn without_instruct_mode_the_reply_opens_with_the_name_and_the_bias() {
    let long = Fixture::read("long");
    let prompt = long.prompt(Kind::Normal);
    assert!(prompt.text.ends_with("\nBob: *Bob sighs.*"));
    let mut quiet = Fixture::read("long");
    quiet.options.user_prompt_bias.clear();
    quiet.options.always_force_name2 = false;
    let prompt = quiet.prompt(Kind::Normal);
    assert!(prompt.text.ends_with("Ada: And after all that?"));
}

#[test]
fn stop_strings_come_from_the_names_the_templates_and_the_user() {
    let plain = Fixture::read("plain");
    let prompt = plain.prompt(Kind::Normal);
    assert_eq!(
        prompt.stops,
        [
            "\nAda:",
            "\n<|im_end|>",
            "\n<|im_start|>user",
            "\n<|im_start|>assistant",
            "\n<|im_start|>system"
        ]
    );
    let long = Fixture::read("long");
    assert!(
        long.prompt(Kind::Normal)
            .stops
            .contains(&"Ada says".to_owned())
    );
}

#[test]
fn a_single_line_reply_stops_at_the_first_newline() {
    let mut long = Fixture::read("long");
    long.options.single_line = true;
    long.options.custom_stops_macro = false;
    let found = stops(
        &long.options,
        &long.context(),
        &mut Variables::default(),
        Kind::Normal,
        true,
        None,
    );
    assert_eq!(found.first().map(String::as_str), Some("\n"));
    assert!(found.contains(&"{{user}} says".to_owned()));
}

#[test]
fn the_context_templates_markers_stop_the_reply_when_it_says_so() {
    let mut long = Fixture::read("long");
    let context = long.context();
    let without = stops(
        &long.options,
        &context,
        &mut Variables::default(),
        Kind::Normal,
        true,
        None,
    );
    assert!(!without.contains(&"\n***".to_owned()));
    long.options.context.use_stop_strings = true;
    let with = stops(
        &long.options,
        &context,
        &mut Variables::default(),
        Kind::Normal,
        true,
        None,
    );
    assert_eq!(
        with.iter().filter(|stop| *stop == "\n***").count(),
        1,
        "{with:?}"
    );
}

#[test]
fn collapsing_newlines_leaves_no_blank_line() {
    let mut plain = Fixture::read("plain");
    assert!(plain.prompt(Kind::Normal).text.contains("\n\n"));
    plain.options.collapse_newlines = true;
    assert!(!plain.prompt(Kind::Normal).text.contains("\n\n"));
}

#[test]
fn a_story_string_in_the_chat_goes_in_at_its_depth() {
    let mut plain = Fixture::read("plain");
    plain.options.context.position = Position::InChat;
    plain.options.context.depth = 1;
    let prompt = plain.prompt(Kind::Normal);
    assert!(
        prompt
            .text
            .starts_with("<|im_start|>user\nAda: Is the light ever off?")
    );
    let injected = prompt
        .parts
        .iter()
        .find(|part| part.source == Source::Injected)
        .unwrap();
    assert!(
        injected
            .text
            .starts_with("<|im_start|>system\nWrite Bob's next reply")
    );
    let sources: Vec<Source> = prompt.parts.iter().map(|part| part.source).collect();
    let at = sources
        .iter()
        .position(|source| *source == Source::Injected)
        .unwrap();
    assert_eq!(sources[at + 1], Source::Chat(4), "one message from the end");
}

#[test]
fn the_parts_join_into_the_prompt() {
    let plain = Fixture::read("plain");
    let prompt = plain.prompt(Kind::Continue);
    let joined: String = prompt.parts.iter().map(|part| part.text.as_str()).collect();
    assert_eq!(joined, prompt.text);
    assert_eq!(prompt.parts.last().unwrap().source, Source::Chat(4));
}

#[test]
fn a_user_alignment_message_opens_a_chat_that_starts_with_the_character() {
    let mut plain = Fixture::read("plain");
    if let Some(instruct) = plain.options.instruct.as_mut() {
        instruct.user_alignment_message = "Let's begin, {{char}}.".to_owned();
    }
    let prompt = plain.prompt(Kind::Normal);
    let alignment = prompt
        .parts
        .iter()
        .find(|part| part.source == Source::Alignment)
        .unwrap();
    assert_eq!(
        alignment.text,
        "<|im_start|>user\nLet's begin, Bob.<|im_end|>\n"
    );
}

#[test]
fn a_macro_that_sets_a_variable_reaches_the_chat_file() {
    let mut plain = Fixture::read("plain");
    plain.card.description = "{{setvar::visits::3}}{{char}} keeps a log.".to_owned();
    let context = plain.context();
    let header = plain.chat.header().unwrap();
    let mut variables = Variables::new(header.variables(), plain.settings.variables());
    let turn = taverne::prompt::build::text_completion::build::Inputs {
        summary: None,
        card: &plain.card,
        persona: plain.persona.as_ref(),
        chat: &plain.chat,
        world_info: None,
        note: &plain.note,
        chara_note: None,
        group: None,
        member_depth_prompts: &[],
        kind: Kind::Normal,
    };
    let context = taverne::prompt::macros::context::Context {
        description: plain.card.description.clone(),
        ..context
    };
    let prompt = taverne::prompt::build::text_completion::build::build(
        &turn,
        &plain.options,
        &context,
        &mut variables,
        &super::guesstimate,
    )
    .unwrap();
    assert!(prompt.text.contains("\nBob keeps a log.\n"));
    assert!(plain.chat.set_variables(variables.chat()));
    plain.settings.set_variables(variables.global());
    let saved = plain.chat.header().unwrap().variables().cloned();
    let mut want = Map::new();
    want.insert("visits".to_owned(), json!("3"));
    assert_eq!(saved, Some(want));
    let mut again = Variables::new(plain.chat.header().unwrap().variables(), None);
    assert_eq!(evaluate("{{getvar::visits}}", &context, &mut again), "3");
}

#[test]
fn carriage_returns_leave_the_parts_as_well_as_the_prompt() {
    let mut plain = Fixture::read("plain");
    let last = plain.chat.len() - 1;
    assert!(plain.chat.edit(last, "Line one.\r\nLine two."));
    let prompt = plain.prompt(Kind::Normal);
    assert!(prompt.text.contains("Line one.\nLine two."));
    let joined: String = prompt.parts.iter().map(|part| part.text.as_str()).collect();
    assert_eq!(joined, prompt.text);
}
