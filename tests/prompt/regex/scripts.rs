//! Which scripts run where, and what their replacement makes of a match, as
//! `getRegexedString` and `runRegexScript` in SillyTavern 1.19.0 decide.

use serde_json::{Value, json};
use taverne::format::card::Card;
use taverne::prompt::macros::context::Context;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::regex::script::{Placement, Script};
use taverne::prompt::regex::scripts::{At, Character, Preset, Scripts, Sources, Stage};
use taverne::store::settings::file::Settings;

const PLACEMENTS: [Placement; 5] = [
    Placement::UserInput,
    Placement::AiOutput,
    Placement::SlashCommand,
    Placement::WorldInfo,
    Placement::Reasoning,
];

fn context() -> Context {
    Context {
        user: "Ada".to_owned(),
        char: "Zoe".to_owned(),
        ..Context::default()
    }
}

fn at(placement: Placement, stage: Stage) -> At<'static> {
    At {
        placement,
        stage,
        depth: None,
        edit: false,
        character: None,
    }
}

fn script(fields: Value) -> Script {
    let mut raw = json!({
        "scriptName": "test",
        "findRegex": "/x/g",
        "replaceString": "y",
        "placement": [2],
    });
    for (key, value) in fields.as_object().expect("an object") {
        raw[key] = value.clone();
    }
    Script::from_value(&raw)
}

fn apply(script: Script, text: &str, at: &At<'_>) -> String {
    Scripts::new(vec![script]).apply(text, at, &context(), &mut Variables::default())
}

#[test]
fn a_script_runs_only_at_the_places_it_lists() {
    for listed in PLACEMENTS {
        for asked in PLACEMENTS {
            let found = apply(
                script(json!({ "placement": [listed.number()] })),
                "x",
                &at(asked, Stage::Stored),
            );
            let expected = if listed == asked { "y" } else { "x" };
            assert_eq!(found, expected, "listed {listed:?}, asked {asked:?}");
        }
    }
}

#[test]
fn a_script_runs_only_at_its_stage() {
    let cases = [
        (false, false, Stage::Stored, "y"),
        (false, false, Stage::Prompt, "x"),
        (false, true, Stage::Stored, "x"),
        (false, true, Stage::Prompt, "y"),
        (true, false, Stage::Stored, "x"),
        (true, false, Stage::Prompt, "x"),
        (true, true, Stage::Prompt, "y"),
    ];
    for (markdown_only, prompt_only, stage, expected) in cases {
        let found = apply(
            script(json!({ "markdownOnly": markdown_only, "promptOnly": prompt_only })),
            "x",
            &at(Placement::AiOutput, stage),
        );
        assert_eq!(
            found, expected,
            "markdown only {markdown_only}, prompt only {prompt_only}, {stage:?}"
        );
    }
}

#[test]
fn an_edit_runs_only_the_scripts_that_run_on_edit() {
    for (run_on_edit, expected) in [(true, "y"), (false, "x")] {
        let found = apply(
            script(json!({ "runOnEdit": run_on_edit })),
            "x",
            &At {
                edit: true,
                ..at(Placement::AiOutput, Stage::Stored)
            },
        );
        assert_eq!(found, expected, "run on edit {run_on_edit}");
    }
}

#[test]
fn a_script_runs_only_within_its_depth_range() {
    let cases: [(Value, Value, Option<i64>, &str); 12] = [
        (json!(null), json!(null), Some(5), "y"),
        (json!(2), json!(null), Some(1), "x"),
        (json!(2), json!(null), Some(2), "y"),
        (json!(null), json!(3), Some(3), "y"),
        (json!(null), json!(3), Some(4), "x"),
        (json!(1), json!(3), Some(0), "x"),
        (json!(1), json!(3), None, "y"),
        (json!(-1), json!(null), Some(-1), "y"),
        (json!(-2), json!(null), Some(-5), "y"),
        (json!(null), json!(-1), Some(9), "y"),
        (json!("2"), json!(null), Some(1), "x"),
        (json!("deep"), json!(null), Some(1), "y"),
    ];
    for (min, max, depth, expected) in cases {
        let found = apply(
            script(json!({ "minDepth": min, "maxDepth": max })),
            "x",
            &At {
                depth,
                ..at(Placement::AiOutput, Stage::Stored)
            },
        );
        assert_eq!(found, expected, "min {min}, max {max}, depth {depth:?}");
    }
}

#[test]
fn the_replacement_reads_the_groups() {
    let stored = at(Placement::AiOutput, Stage::Stored);
    let cases = [
        (r"/(\w+)@(\w+)/", "$2 at $1", "ada@home", "home at ada"),
        (r"/(?<who>\w+)!/", "<$<who>>", "hey!", "<hey>"),
        (r"/\w+/", "[{{match}}]", "hey", "[hey]"),
        (r"/\w+/", "[{{MATCH}}|$0]", "hey", "[hey|hey]"),
        (r"/(a)|(b)/", "[$2]", "a", "[]"),
        (r"/(x)/", "$<missing>", "x", ""),
        (r"/b(x)/", "$2", "abx", "a1"),
        (r"/(x)/", "$2", "x", ""),
        (r"/(x)/", "$3", "ax", "aax"),
        (r"/(x)/", "$4", "x", ""),
        (r"/x/", "$$ and $a", "x", "$$ and $a"),
        (r"/x/", "{{char}} met {{user}}", "x", "Zoe met Ada"),
        (r"/(.+)/", "$1", "{{user}}", "Ada"),
    ];
    for (find, replace, text, expected) in cases {
        let found = apply(
            script(json!({ "findRegex": find, "replaceString": replace })),
            text,
            &stored,
        );
        assert_eq!(found, expected, "{find} -> {replace} on {text}");
    }
}

#[test]
fn the_trim_strings_leave_each_group() {
    let stored = at(Placement::AiOutput, Stage::Stored);
    let trimmed = |trim: Value, replace: &str, at: &At<'_>| {
        apply(
            script(json!({
                "findRegex": r"/^(.*)$/",
                "replaceString": replace,
                "trimStrings": trim,
            })),
            "Zoe: well, um, Bob: yes",
            at,
        )
    };
    let cases: [(Value, &str, &str); 4] = [
        (json!([]), "$1", "Zoe: well, um, Bob: yes"),
        (json!(["um, "]), "$1", "Zoe: well, Bob: yes"),
        (json!(["{{char}}: ", "um, "]), "$1", "well, Bob: yes"),
        (json!(["um, "]), "um, $1", "um, Zoe: well, Bob: yes"),
    ];
    for (trim, replace, expected) in cases {
        assert_eq!(trimmed(trim.clone(), replace, &stored), expected, "{trim}");
    }
    let spoken_by_bob = At {
        character: Some("Bob"),
        ..stored
    };
    assert_eq!(
        trimmed(json!(["{{char}}: "]), "$1", &spoken_by_bob),
        "Zoe: well, um, yes"
    );
}

#[test]
fn the_find_pattern_reads_macros_as_it_is_told() {
    let stored = at(Placement::AiOutput, Stage::Stored);
    let context = Context {
        user: "A.a".to_owned(),
        ..context()
    };
    let cases = [
        (0, "/{{user}}/", "Aba {{user}}", "Aba !"),
        (1, "/{{user}}/", "Aba A.a", "! A.a"),
        (2, "/{{user}}/", "Aba A.a", "Aba !"),
        (2, "/\\b{{user}}\\b/g", "A.a A.a", "! !"),
    ];
    for (substitute, find, text, expected) in cases {
        let scripts = Scripts::new(vec![script(json!({
            "findRegex": find,
            "replaceString": "!",
            "substituteRegex": substitute,
        }))]);
        let found = scripts.apply(text, &stored, &context, &mut Variables::default());
        assert_eq!(found, expected, "substitute {substitute} on {text}");
    }
}

#[test]
fn a_disabled_or_empty_script_changes_nothing() {
    let stored = at(Placement::AiOutput, Stage::Stored);
    assert_eq!(
        apply(script(json!({ "disabled": true })), "x", &stored),
        "x"
    );
    assert_eq!(apply(script(json!({ "findRegex": "" })), "x", &stored), "x");
}

#[test]
fn the_scripts_run_in_turn_each_on_what_the_last_left() {
    let scripts = Scripts::new(vec![
        script(json!({ "findRegex": "/a/g", "replaceString": "b" })),
        script(json!({ "findRegex": "/b/g", "replaceString": "c" })),
    ]);
    let found = scripts.apply(
        "ab",
        &at(Placement::AiOutput, Stage::Stored),
        &context(),
        &mut Variables::default(),
    );
    assert_eq!(found, "cc");
}

#[test]
fn a_text_one_script_empties_stays_empty() {
    let scripts = Scripts::new(vec![
        script(json!({ "findRegex": "/^DROP.*$/", "replaceString": "" })),
        script(json!({ "findRegex": "/^/", "replaceString": "[WI] " })),
    ]);
    let found = scripts.apply(
        "DROP me",
        &at(Placement::AiOutput, Stage::Stored),
        &context(),
        &mut Variables::default(),
    );
    assert_eq!(found, "");
}

#[test]
fn the_scripts_come_global_then_preset_then_character_where_allowed() {
    let named = |name: &str| json!([{ "scriptName": name, "findRegex": "/x/", "placement": [2] }]);
    let mut card = Card::default();
    card.extensions
        .unknown
        .insert("regex_scripts".to_owned(), named("character"));
    let extensions = json!({ "regex_scripts": named("preset") });
    let names = |settings: Value| {
        let settings = Settings::parse(&settings.to_string()).expect("the settings parse");
        let scripts = Scripts::gather(&Sources {
            settings: &settings,
            character: Some(Character {
                avatar: "Zoe.png",
                card: &card,
            }),
            preset: Some(Preset {
                api: "openai",
                name: "Mine",
                extensions: Some(&extensions),
            }),
        });
        scripts
            .scripts()
            .iter()
            .map(|script| script.name.clone())
            .collect::<Vec<_>>()
    };

    let everything = json!({ "extension_settings": {
        "regex": named("global"),
        "character_allowed_regex": ["Zoe.png"],
        "preset_allowed_regex": { "openai": ["Mine"] },
    }});
    assert_eq!(names(everything), ["global", "preset", "character"]);

    let not_allowed = json!({ "extension_settings": {
        "regex": named("global"),
        "character_allowed_regex": ["Bob.png"],
        "preset_allowed_regex": { "textgenerationwebui": ["Mine"] },
    }});
    assert_eq!(names(not_allowed), ["global"]);

    let disabled = json!({ "extension_settings": {
        "regex": named("global"),
        "disabledExtensions": ["regex"],
    }});
    assert!(names(disabled).is_empty());
}
