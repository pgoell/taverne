use serde_json::{Value, json};
use taverne::format::chat::{Chat, Header};
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::macros::engine::evaluate;
use taverne::store::settings::file::Settings;

use crate::fixture;

/// Which of the two stores a row is run against. Every row is run against
/// both, with the `global` names of the macros in the second pass, because the
/// two families differ in nothing but the store they reach.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Store {
    Chat,
    Global,
}

/// The pairs of names, chat form first. A name that carries another as its
/// start, such as `setvarkey`, is rewritten by the shorter pair.
const FAMILIES: [(&str, &str); 9] = [
    ("getvar", "getglobalvar"),
    ("setvar", "setglobalvar"),
    ("addvar", "addglobalvar"),
    ("incvar", "incglobalvar"),
    ("decvar", "decglobalvar"),
    ("hasvar", "hasglobalvar"),
    ("deletevar", "deleteglobalvar"),
    ("varexists", "globalvarexists"),
    ("flushvar", "flushglobalvar"),
];

/// One row of the table: what it shows, the store the text starts against, the
/// text, what the text writes, and the store the text leaves behind.
struct Row {
    shows: &'static str,
    start: Value,
    input: &'static str,
    want: &'static str,
    after: Value,
}

#[track_caller]
fn check(rows: &[Row]) {
    let mut wrong = Vec::new();
    for row in rows {
        for store in [Store::Chat, Store::Global] {
            if let Some(found) = ran(row, store) {
                wrong.push(found);
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} runs differ:\n{}",
        wrong.len(),
        rows.len() * 2,
        wrong.join("\n")
    );
}

/// Runs one row against one store and reports what differs, if anything. The
/// store the row does not name has to stay empty, so that a macro of one
/// family never reaches the other's store.
fn ran(row: &Row, store: Store) -> Option<String> {
    let input = written_for(row.input, store);
    let want = written_for(row.want, store);
    let start = row.start.as_object().expect("a row starts from an object");
    let mut variables = match store {
        Store::Chat => Variables::new(Some(start), None),
        Store::Global => Variables::new(None, Some(start)),
    };

    let got = evaluate(&input, &fixture(), &mut variables);

    let (reached, untouched) = match store {
        Store::Chat => (variables.chat(), variables.global()),
        Store::Global => (variables.global(), variables.chat()),
    };
    let after = Value::Object(reached.clone());
    if got == want && after == row.after && untouched.is_empty() {
        return None;
    }
    Some(format!(
        "{} ({store:?})\n  {input:?}\n  want {:?} in {}\n  got  {got:?} in {} and {} beside it",
        row.shows,
        want,
        row.after,
        after,
        Value::Object(untouched.clone()),
    ))
}

fn written_for(input: &str, store: Store) -> String {
    match store {
        Store::Chat => input.to_owned(),
        Store::Global => FAMILIES
            .iter()
            .fold(input.to_owned(), |text, (chat, global)| {
                text.replace(chat, global)
            }),
    }
}

#[test]
fn every_variable_macro_reads_and_writes_its_store() {
    check(&[
        Row {
            shows: "getvar reads what setvar stored",
            start: json!({}),
            input: "{{setvar::mood::warm}}{{getvar::mood}}",
            want: "warm",
            after: json!({ "mood": "warm" }),
        },
        Row {
            shows: "a name nobody set reads as nothing",
            start: json!({}),
            input: "[{{getvar::mood}}]",
            want: "[]",
            after: json!({}),
        },
        Row {
            shows: "setvar writes nothing where it stands",
            start: json!({}),
            input: "[{{setvar::mood::warm}}]",
            want: "[]",
            after: json!({ "mood": "warm" }),
        },
        Row {
            shows: "setvar stores a number as text",
            start: json!({}),
            input: "{{setvar::turns::5}}",
            want: "",
            after: json!({ "turns": "5" }),
        },
        Row {
            shows: "a variable's name is read as it is written",
            start: json!({ "Mood": "warm" }),
            input: "{{getvar::Mood}}[{{getvar::mood}}]",
            want: "warm[]",
            after: json!({ "Mood": "warm" }),
        },
        Row {
            shows: "getvar writes a stored list the way JSON writes it",
            start: json!({ "seen": ["a", "b"] }),
            input: "{{getvar::seen}}",
            want: r#"["a","b"]"#,
            after: json!({ "seen": ["a", "b"] }),
        },
        Row {
            shows: "getvar writes a stored object the way JSON writes it",
            start: json!({ "card": { "name": "Bob", "age": 7 } }),
            input: "{{getvar::card}}",
            want: r#"{"name":"Bob","age":7}"#,
            after: json!({ "card": { "name": "Bob", "age": 7 } }),
        },
        Row {
            shows: "a stored null and a stored flag read as JavaScript writes them",
            start: json!({ "gone": null, "on": true }),
            input: "[{{getvar::gone}}][{{getvar::on}}]",
            want: "[][true]",
            after: json!({ "gone": null, "on": true }),
        },
        Row {
            shows: "addvar sums two numbers stored as text",
            start: json!({ "turns": "5" }),
            input: "{{addvar::turns::3}}{{getvar::turns}}",
            want: "8",
            after: json!({ "turns": 8 }),
        },
        Row {
            shows: "addvar sums a number stored as a number",
            start: json!({ "turns": 5 }),
            input: "{{addvar::turns::3}}{{getvar::turns}}",
            want: "8",
            after: json!({ "turns": 8 }),
        },
        Row {
            shows: "addvar counts a name nobody set as zero",
            start: json!({}),
            input: "{{addvar::turns::3}}{{getvar::turns}}",
            want: "3",
            after: json!({ "turns": 3 }),
        },
        Row {
            shows: "addvar ignores the space around a number",
            start: json!({ "turns": " 5 " }),
            input: "{{addvar::turns:: 3 }}{{getvar::turns}}",
            want: "8",
            after: json!({ "turns": 8 }),
        },
        Row {
            shows: "addvar keeps a fraction",
            start: json!({ "share": "0.5" }),
            input: "{{addvar::share::0.25}}{{getvar::share}}",
            want: "0.75",
            after: json!({ "share": 0.75 }),
        },
        Row {
            shows: "addvar joins two values that are no numbers",
            start: json!({ "note": "ab" }),
            input: "{{addvar::note::cd}}{{getvar::note}}",
            want: "abcd",
            after: json!({ "note": "abcd" }),
        },
        Row {
            shows: "addvar joins when only one side is a number",
            start: json!({ "turns": "5" }),
            input: "{{addvar::turns::x}}{{getvar::turns}}",
            want: "5x",
            after: json!({ "turns": "5x" }),
        },
        Row {
            shows: "addvar adds to a list and stores the list as JSON text",
            start: json!({ "seen": ["a"] }),
            input: "{{addvar::seen::b}}{{getvar::seen}}",
            want: r#"["a","b"]"#,
            after: json!({ "seen": r#"["a","b"]"# }),
        },
        Row {
            shows: "a list takes the value as text",
            start: json!({ "seen": [] }),
            input: "{{addvar::seen::2}}{{getvar::seen}}",
            want: r#"["2"]"#,
            after: json!({ "seen": r#"["2"]"# }),
        },
        Row {
            shows: "incvar writes the value it stored",
            start: json!({ "turns": "5" }),
            input: "{{incvar::turns}}",
            want: "6",
            after: json!({ "turns": 6 }),
        },
        Row {
            shows: "decvar writes the value it stored",
            start: json!({ "turns": 1 }),
            input: "{{decvar::turns}}",
            want: "0",
            after: json!({ "turns": 0 }),
        },
        Row {
            shows: "incvar counts a name nobody set as zero",
            start: json!({}),
            input: "{{incvar::turns}}",
            want: "1",
            after: json!({ "turns": 1 }),
        },
        Row {
            shows: "incvar counts a value that is no number as zero",
            start: json!({ "note": "ab" }),
            input: "{{decvar::note}}",
            want: "-1",
            after: json!({ "note": -1 }),
        },
        Row {
            shows: "a call without its name stays in the text",
            start: json!({}),
            input: "{{getvar}} {{setvar::mood}}",
            want: "{{getvar}} {{setvar::mood}}",
            after: json!({}),
        },
        Row {
            shows: "getvar reads a stored number the way JavaScript writes it",
            start: json!({ "n": " 5 " }),
            input: "{{getvar::n}}",
            want: "5",
            after: json!({ "n": " 5 " }),
        },
        Row {
            shows: "getvar drops a trailing zero, as Number does",
            start: json!({ "n": "1.50" }),
            input: "{{getvar::n}}",
            want: "1.5",
            after: json!({ "n": "1.50" }),
        },
        Row {
            shows: "hasvar before and after a name is set",
            start: json!({}),
            input: "[{{hasvar::mood}}]{{setvar::mood::warm}}[{{hasvar::mood}}]",
            want: "[false][true]",
            after: json!({ "mood": "warm" }),
        },
        Row {
            shows: "deletevar takes a name out and writes nothing",
            start: json!({ "mood": "warm" }),
            input: "[{{deletevar::mood}}][{{hasvar::mood}}][{{getvar::mood}}]",
            want: "[][false][]",
            after: json!({}),
        },
        Row {
            shows: "deletevar leaves a name nobody set alone",
            start: json!({}),
            input: "[{{deletevar::nothing}}]",
            want: "[]",
            after: json!({}),
        },
        Row {
            shows: "setvarkey makes a list when the key is a number",
            start: json!({}),
            input: "{{setvarkey::seen::0::a}}{{setvarkey::seen::1::b}}{{getvar::seen}}",
            want: r#"["a","b"]"#,
            after: json!({ "seen": r#"["a","b"]"# }),
        },
        Row {
            shows: "setvarkey leaves the places it skipped empty",
            start: json!({}),
            input: "{{setvarkey::seen::2::c}}{{getvar::seen}}",
            want: r#"[null,null,"c"]"#,
            after: json!({ "seen": r#"[null,null,"c"]"# }),
        },
        Row {
            shows: "setvarkey makes an object for any other key",
            start: json!({}),
            input: "{{setvarkey::card::name::Bob}}{{getvar::card}}",
            want: r#"{"name":"Bob"}"#,
            after: json!({ "card": r#"{"name":"Bob"}"# }),
        },
        Row {
            shows: "setvarkey writes over the place it names",
            start: json!({}),
            input: "{{setvarkey::seen::0::a}}{{setvarkey::seen::0::z}}{{getvar::seen}}",
            want: r#"["z"]"#,
            after: json!({ "seen": r#"["z"]"# }),
        },
        Row {
            shows: "setvarkey makes the list but holds no place below zero",
            start: json!({}),
            input: "{{setvarkey::seen::-1::x}}{{getvar::seen}}",
            want: "[]",
            after: json!({ "seen": "[]" }),
        },
        Row {
            shows: "setvarkey leaves a name holding no list or object alone",
            start: json!({ "plain": "warm" }),
            input: "{{setvarkey::plain::0::x}}{{getvar::plain}}",
            want: "warm",
            after: json!({ "plain": "warm" }),
        },
        Row {
            shows: "getvarkey reads a place of a list",
            start: json!({ "seen": r#"["a","b"]"# }),
            input: "[{{getvarkey::seen::1}}]",
            want: "[b]",
            after: json!({ "seen": r#"["a","b"]"# }),
        },
        Row {
            shows: "getvarkey reads a field of an object",
            start: json!({ "card": r#"{"name":"Bob"}"# }),
            input: "[{{getvarkey::card::name}}][{{getvarkey::card::age}}]",
            want: "[Bob][]",
            after: json!({ "card": r#"{"name":"Bob"}"# }),
        },
        Row {
            shows: "getvarkey reads a number of a list as a number",
            start: json!({ "seen": "[1,2]" }),
            input: "{{getvarkey::seen::0}}",
            want: "1",
            after: json!({ "seen": "[1,2]" }),
        },
        Row {
            shows: "getvarkey on a list wants a number for a key",
            start: json!({ "seen": r#"["a","b"]"# }),
            input: "[{{getvarkey::seen::nope}}]",
            want: "[]",
            after: json!({ "seen": r#"["a","b"]"# }),
        },
        Row {
            shows: "getvarkey on a name nobody set reads as nothing",
            start: json!({}),
            input: "[{{getvarkey::nothing::0}}]",
            want: "[]",
            after: json!({}),
        },
        Row {
            shows: "getvarkey on a name holding no list or object reads the name",
            start: json!({ "plain": "warm" }),
            input: "{{getvarkey::plain::0}}",
            want: "warm",
            after: json!({ "plain": "warm" }),
        },
        Row {
            shows: "the key form answers to its index spelling too",
            start: json!({}),
            input: "{{setvarindex::seen::0::a}}{{getvarindex::seen::0}}",
            want: "a",
            after: json!({ "seen": r#"["a"]"# }),
        },
        Row {
            shows: "addvar and getvarkey work on the same list",
            start: json!({ "seen": r#"["a"]"# }),
            input: "{{addvar::seen::b}}{{getvarkey::seen::1}}",
            want: "b",
            after: json!({ "seen": r#"["a","b"]"# }),
        },
        Row {
            shows: "the exists and flush spellings reach the same macros",
            start: json!({ "mood": "warm" }),
            input: "[{{varexists::mood}}]{{flushvar::mood}}[{{varexists::mood}}]",
            want: "[true][false]",
            after: json!({}),
        },
    ]);
}

#[test]
fn a_variable_macro_answers_to_its_name_in_any_case() {
    let mut variables = Variables::default();

    let got = evaluate(
        "{{SetVar::mood::warm}}{{GETGLOBALVAR::mood}}[{{GetVar::mood}}]",
        &fixture(),
        &mut variables,
    );

    assert_eq!(got, "[warm]");
    assert!(variables.global().is_empty());
}

#[test]
fn the_text_is_run_in_the_order_it_is_written() {
    let mut variables = Variables::default();

    let got = evaluate(
        "{{getvar::turns}}|{{setvar::turns::1}}{{getvar::turns}}|{{incvar::turns}}{{incvar::turns}}|{{setvar::turns::9}}{{getvar::turns}}",
        &fixture(),
        &mut variables,
    );

    assert_eq!(got, "|1|23|9");
    assert_eq!(variables.chat()["turns"], "9");
}

#[test]
fn one_store_carries_from_one_text_to_the_next() {
    let context = fixture();
    let mut variables = Variables::default();

    assert_eq!(evaluate("{{incvar::turns}}", &context, &mut variables), "1");
    assert_eq!(evaluate("{{incvar::turns}}", &context, &mut variables), "2");
    assert_eq!(evaluate("{{getvar::turns}}", &context, &mut variables), "2");
}

#[test]
fn what_a_text_set_is_in_the_chat_header_after_the_save() {
    let stored = concat!(
        r#"{"user_name":"Ada","chat_metadata":{"integrity":"abc","variables":{"turns":"2"}}}"#,
        "\n",
        r#"{"name":"Ada","is_user":true,"mes":"Hi"}"#,
    );
    let mut chat = Chat::parse(stored);
    let mut variables = Variables::new(chat.header().and_then(Header::variables), None);

    let got = evaluate(
        "{{setvar::mood::warm}}{{incvar::turns}} {{getvar::mood}}",
        &fixture(),
        &mut variables,
    );
    assert!(chat.set_variables(variables.chat()));
    let saved = chat.render();

    assert_eq!(got, "3 warm");
    assert_eq!(
        saved.lines().next().expect("the header line"),
        r#"{"user_name":"Ada","chat_metadata":{"integrity":"abc","variables":{"turns":3,"mood":"warm"}}}"#
    );
    let read_again = Chat::parse(&saved);
    let kept = read_again
        .header()
        .and_then(Header::variables)
        .expect("the saved header holds variables");
    assert_eq!(kept.get("mood").expect("mood"), "warm");
    assert_eq!(kept.get("turns").expect("turns"), &json!(3));
}

#[test]
fn what_a_text_set_globally_is_in_the_settings_after_the_save() {
    let stored = "{\n    \"user_avatar\": \"ada.png\"\n}";
    let mut settings = Settings::parse(stored).expect("the settings parse");
    let mut variables = Variables::new(None, settings.variables());

    let got = evaluate("{{setglobalvar::mood::warm}}!", &fixture(), &mut variables);
    settings.set_variables(variables.global());

    assert_eq!(got, "!");
    assert!(variables.chat().is_empty());
    assert_eq!(
        settings.render(),
        "{\n    \"user_avatar\": \"ada.png\",\n    \"extension_settings\": {\n        \"variables\": {\n            \"global\": {\n                \"mood\": \"warm\"\n            }\n        }\n    }\n}"
    );
}

#[test]
fn a_value_stops_growing_at_the_limit() {
    use taverne::prompt::macros::context::variables::MAX_VALUE_BYTES;

    let doubling = "{{addvar::a::{{getvar::a}}}}".repeat(40);
    let mut variables = Variables::default();

    evaluate(
        &format!("{{{{setvar::a::xx}}}}{doubling}"),
        &fixture(),
        &mut variables,
    );

    let held = variables.chat()["a"].as_str().expect("a holds text").len();
    assert!(held <= MAX_VALUE_BYTES, "a holds {held} bytes");
    assert!(
        held * 2 > MAX_VALUE_BYTES,
        "a stopped early at {held} bytes"
    );
}

#[test]
fn a_write_past_the_limit_leaves_the_old_value() {
    let big = "x".repeat(taverne::prompt::macros::context::variables::MAX_VALUE_BYTES + 1);
    let mut variables = Variables::default();

    evaluate(
        &format!("{{{{setvar::a::small}}}}{{{{setvar::a::{big}}}}}"),
        &fixture(),
        &mut variables,
    );

    assert_eq!(variables.chat()["a"], "small");
}

#[test]
fn reading_a_long_value_over_and_over_stops_at_the_limit() {
    use taverne::prompt::macros::context::variables::MAX_VALUE_BYTES;
    use taverne::prompt::macros::engine::MAX_OUTPUT_BYTES;

    let long = "x".repeat(MAX_VALUE_BYTES);
    let mut variables = Variables::new(
        Some(&json!({ "a": long }).as_object().cloned().unwrap()),
        None,
    );

    let got = evaluate(&"{{getvar::a}}".repeat(100), &fixture(), &mut variables);

    assert_eq!(got.len(), MAX_OUTPUT_BYTES);
}
