use serde_json::{Value, json};
use taverne::format::chat::{Chat, NewMessage, Speaker, Timestamp};
use taverne::prompt::build::reasoning::stored::{Kind, Reasoning};
use taverne::prompt::build::reasoning::template::{Settings as Thinking, Template};
use taverne::store::settings::file::Settings;

#[test]
fn reasoning_is_kept_under_sillytaverns_keys_and_read_back() {
    let reasoning = Reasoning {
        text: "weighing it up".to_owned(),
        duration: Some(1234),
        kind: Some(Kind::Parsed),
    };
    let mut message = NewMessage::new(
        Speaker::Character("Zoe".to_owned()),
        "Hello.".to_owned(),
        Timestamp::from_unix_millis(0),
    );
    message.extra = reasoning.to_extra();
    let mut chat = Chat::parse(r#"{"chat_metadata":{}}"#);
    let _index = chat.append(message);

    let again = Chat::parse(&chat.render());
    let line: Value = again.lines()[0].clone();
    assert_eq!(line["extra"]["reasoning"], "weighing it up");
    assert_eq!(line["extra"]["reasoning_duration"], 1234);
    assert_eq!(line["extra"]["reasoning_type"], "parsed");
    let read = again.message(0).as_ref().and_then(Reasoning::of);
    assert_eq!(read, Some(reasoning));
}

#[test]
fn a_line_sillytavern_wrote_reads_the_same() {
    let line = json!({
        "name": "Zoe", "is_user": false, "mes": "Hi.",
        "extra": {"reasoning": "hm", "reasoning_duration": 80, "reasoning_type": "model"},
    });
    let chat = Chat::parse(&format!("{{}}\n{line}"));
    let read = chat.message(0).as_ref().and_then(Reasoning::of);
    assert_eq!(
        read,
        Some(Reasoning {
            text: "hm".to_owned(),
            duration: Some(80),
            kind: Some(Kind::Model),
        })
    );
}

#[test]
fn an_empty_reasoning_or_the_old_placeholder_is_none() {
    for text in ["", "\u{200B}"] {
        let line = json!({"name": "Zoe", "mes": "Hi.", "extra": {"reasoning": text}});
        let chat = Chat::parse(&format!("{{}}\n{line}"));
        assert_eq!(chat.message(0).as_ref().and_then(Reasoning::of), None);
    }
}

#[test]
fn the_settings_keep_the_template_and_fill_what_they_leave_out() {
    let settings = Settings::parse(
        r#"{"power_user":{"reasoning":{"name":"Gemini","prefix":"<thought>","suffix":"</thought>","auto_parse":true,"max_additions":3}}}"#,
    )
    .expect("the settings parse");
    let read = Thinking::read(&settings);
    assert_eq!(read.template.prefix, "<thought>");
    assert_eq!(read.template.separator, "\n\n");
    assert!(read.auto_parse);
    assert!(!read.add_to_prompts);
    assert_eq!(read.max_additions, 3);
    assert_eq!(
        Thinking::read(&Settings::parse("{}").expect("parses")),
        Thinking::default()
    );
}

#[test]
fn a_template_file_reads_with_what_it_leaves_out_empty() {
    let fields = json!({"name": "Blank", "prefix": "", "suffix": ""});
    let template = Template::from_fields(fields.as_object().expect("an object"));
    assert_eq!(template.name, "Blank");
    assert_eq!(template.separator, "");
}
