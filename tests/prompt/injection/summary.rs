use serde_json::{Value, json};
use taverne::format::chat::Chat;
use taverne::prompt::injection::prompts::Place;
use taverne::prompt::injection::summary::{Settings as Summaries, count_words, latest};
use taverne::store::settings::file::Settings;
use taverne::store::settings::personas::Role;

fn settings(memory: Value) -> Summaries {
    let file = Settings::parse(&json!({ "extension_settings": { "memory": memory } }).to_string())
        .expect("the settings parse");
    Summaries::read(&file)
}

/// A chat file of a header and one message per text, `memory` on the ones
/// `summaries` names by index.
fn chat(texts: &[&str], summaries: &[(usize, &str)]) -> Chat {
    let mut lines = vec![json!({"user_name": "Ada", "character_name": "Zoe"})];
    for (index, text) in texts.iter().enumerate() {
        let mut line = json!({"name": "Zoe", "is_user": index % 2 == 1, "mes": text});
        if let Some((_, memory)) = summaries.iter().find(|(at, _)| *at == index) {
            line["extra"] = json!({ "memory": memory });
        }
        lines.push(line);
    }
    Chat::from_lines(lines)
}

#[test]
fn settings_sillytavern_never_saved_read_as_its_defaults() {
    let read = settings(json!({}));

    assert!(!read.summarises, "the default source is extras");
    assert_eq!(read.interval, 10);
    assert_eq!(read.words, 200);
    assert_eq!(read.template, "[Summary: {{summary}}]");
    assert_eq!(read.place, Place::InPrompt);
    assert_eq!(read.role, Role::System);
    assert_eq!(read.depth, 2);
}

#[test]
fn a_position_kept_as_text_reads_as_its_number() {
    let read = settings(json!({"source": "main", "position": "1", "depth": 3}));

    assert!(read.summarises);
    assert_eq!(read.place, Place::InChat);
    assert_eq!(read.depth, 3);
}

#[test]
fn words_are_runs_of_ascii_letters_digits_and_underscores() {
    assert_eq!(count_words("Hello, world! it's 2 o_clock"), 6);
    assert_eq!(count_words("Grüße"), 2);
    assert_eq!(count_words(""), 0);
}

#[test]
fn the_latest_summary_is_never_read_from_the_last_message() {
    let held = chat(&["a", "b", "c"], &[(0, "old"), (2, "on the last")]);

    assert_eq!(latest(&held), Some((0, "old")));
}

#[test]
fn a_summary_is_due_once_the_interval_of_messages_came_after_the_last_one() {
    let read =
        settings(json!({"promptInterval": 3, "prompt": "In {{words}} words.", "promptWords": 20}));

    let short = chat(&["a", "b"], &[]);
    let after = chat(&["a", "b", "c", "d"], &[(1, "held")]);
    let enough = chat(&["a", "b", "c", "d", "e"], &[(1, "held")]);

    assert_eq!(read.due(&short, false), None, "shorter than the interval");
    assert_eq!(read.due(&after, false), None, "two messages since the last");
    assert_eq!(read.due(&enough, false).as_deref(), Some("In 20 words."));
    assert_eq!(read.due(&short, true).as_deref(), Some("In 20 words."));
}

#[test]
fn enough_words_call_for_a_summary_however_few_messages_hold_them() {
    let read = settings(json!({"promptInterval": 50, "promptForceWords": 4}));
    let held = chat(&["one two", "three four five"], &[]);

    assert_eq!(
        read.due(&held, false),
        None,
        "the chat is shorter than the interval"
    );
    let read = settings(json!({"promptInterval": 2, "promptForceWords": 4}));
    let long = chat(&["x", "y", "z", "one two three four"], &[(2, "held")]);
    assert!(read.due(&long, false).is_some());
}

#[test]
fn an_interval_of_zero_makes_no_summary_unless_asked() {
    let read = settings(json!({"promptInterval": 0, "promptForceWords": 1}));
    let held = chat(&["a b c"], &[]);

    assert_eq!(read.due(&held, false), None);
    assert!(read.due(&held, true).is_some());
}

#[test]
fn the_summary_goes_in_its_template_trimmed_or_after_summary_with_none() {
    let held = chat(&["a", "b", "c"], &[(1, "  Ada left.  ")]);

    let templated =
        settings(json!({"template": "<{{SUMMARY}}>", "position": 1, "depth": 4, "role": 2}));
    let found = templated.summary(&held).unwrap();
    assert_eq!(found.text, "<Ada left.>");
    assert_eq!(
        (found.place, found.depth, found.role),
        (Place::InChat, 4, Role::Assistant)
    );

    let bare = settings(json!({"template": ""}));
    assert_eq!(bare.summary(&held).unwrap().text, "Summary: Ada left.");
}
