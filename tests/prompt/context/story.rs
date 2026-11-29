use serde_json::Value;
use taverne::prompt::macros::context::Context;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::template::context::handlebars::Template;
use taverne::prompt::template::context::preset::{Position, Preset};
use taverne::prompt::template::context::story::{Ending, Story};

use super::{read, report};

/// The inputs behind `golden/params-<fields>.json`, split the way taverne
/// splits them: the card's fields and the names in the macro context, the rest
/// in the story.
fn inputs(fields: &str) -> (Context, Story) {
    let params: Value =
        serde_json::from_str(&read(&format!("golden/params-{fields}.json"))).unwrap();
    let at = |key: &str| params[key].as_str().unwrap().to_owned();
    assert_eq!(at("loreBefore"), at("wiBefore"));
    assert_eq!(at("loreAfter"), at("wiAfter"));
    assert_eq!(at("mesExamplesRaw"), at("mesExamples"));
    let context = Context {
        user: at("user"),
        char: at("char"),
        description: at("description"),
        personality: at("personality"),
        scenario: at("scenario"),
        ..Context::default()
    };
    let story = Story {
        system: at("system"),
        wi_before: at("wiBefore"),
        wi_after: at("wiAfter"),
        anchor_before: at("anchorBefore"),
        anchor_after: at("anchorAfter"),
        persona: at("persona"),
        mes_examples: at("mesExamples"),
        mes_examples_raw: at("mesExamplesRaw"),
    };
    (context, story)
}

/// The story string of a recorded template, from the shipped preset it belongs
/// to or from the fixture that holds it.
fn source(name: &str) -> String {
    if name == "custom" {
        return read("golden/custom.hbs");
    }
    let preset = Preset::parse(&read(&format!("presets/{name}.json"))).unwrap();
    preset.settings().story_string.clone()
}

#[test]
fn the_rendered_story_strings_match_the_ones_recorded_from_sillytavern() {
    let names = ["custom", "Default", "OldDefault", "simple-proxy-for-tavern"];
    let mut wrong = Vec::new();
    for fields in ["full", "empty"] {
        let (context, story) = inputs(fields);
        for name in names {
            let want = read(&format!("golden/{name}-{fields}.txt"));
            let template = Template::parse(&source(name)).unwrap();
            let got = story.render(
                &template,
                &context,
                &mut Variables::default(),
                Ending::of(Position::InPrompt, true),
            );
            if got != want {
                wrong.push(format!(
                    "{name}, {fields} fields\n  want {want:?}\n  got  {got:?}"
                ));
            }
        }
    }
    report(&wrong, names.len() * 2);
}

/// Each part of this template answers a different pass.
///
/// `{{#if scenario}}` is left out although the field holds text, because the
/// macro in it resolves to nothing before Handlebars tests it: the first pass
/// runs ahead of the second.
///
/// `{{description}}` holds a macro and comes out resolved, by the same pass.
///
/// `{{system}}` holds `{{original}}`, a macro whose answer is Handlebars text.
/// That text reaches the output as it is written, because the second pass
/// compiles the template and never the parameters. It survives the third pass
/// too, which knows no `#if` macro.
///
/// `{{model}}` is no story string parameter, so the second pass resolves it as
/// a macro, which is SillyTavern's `helperMissing`.
///
/// `{{trim}}` survives the second pass as itself and the third pass takes it
/// away with the two newlines ahead of it. The newline at the end is the one
/// [`Ending::Newline`] puts back.
#[test]
fn every_shipped_story_string_renders_as_sillytavern_renders_it() {
    let recorded: Value = serde_json::from_str(&read("golden/shipped.json")).unwrap();
    let recorded = recorded.as_object().unwrap();
    assert_eq!(recorded.len(), 34);
    let (context, story) = inputs("full");
    let wrong: Vec<String> = recorded
        .iter()
        .filter_map(|(name, want)| {
            let want = want.as_str().unwrap();
            let preset = Preset::parse(&read(&format!("presets/{name}"))).unwrap();
            let template = Template::parse(&preset.settings().story_string).unwrap();
            let got = story.render(
                &template,
                &context,
                &mut Variables::default(),
                Ending::of(Position::InPrompt, true),
            );
            (got != want).then(|| format!("{name}\n  want {want:?}\n  got  {got:?}"))
        })
        .collect();
    report(&wrong, recorded.len());
}

#[test]
fn the_three_passes_run_in_order() {
    let context = Context {
        user: "Ada".to_owned(),
        char: "Bob".to_owned(),
        model: "a-model".to_owned(),
        description: "{{user}}'s friend".to_owned(),
        scenario: "{{// nothing to say}}".to_owned(),
        original: Some("{{#unless description}}X{{/unless}}".to_owned()),
        ..Context::default()
    };
    let story = Story {
        system: "{{original}}".to_owned(),
        ..Story::default()
    };
    let template = Template::parse(
        "{{#if scenario}}S: {{scenario}}\n{{/if}}{{description}}\n{{system}}\nmodel={{model}}\n\n{{trim}}",
    )
    .unwrap();

    let got = story.render(
        &template,
        &context,
        &mut Variables::default(),
        Ending::of(Position::InPrompt, true),
    );

    assert_eq!(
        got,
        "Ada's friend\n{{#unless description}}X{{/unless}}\nmodel=a-model\n"
    );
}

#[test]
fn an_empty_story_string_gets_no_newline() {
    let template = Template::parse("{{#if description}}{{description}}{{/if}}{{trim}}").unwrap();
    let got = Story::default().render(
        &template,
        &Context::default(),
        &mut Variables::default(),
        Ending::of(Position::InPrompt, true),
    );
    assert_eq!(got, "");
}

#[test]
fn the_leading_newlines_go_and_a_single_trailing_one_stays() {
    let context = Context {
        description: "A tinkerer.".to_owned(),
        ..Context::default()
    };
    let template = Template::parse("\n\n\n{{description}}\n").unwrap();
    let ending = Ending::of(Position::InPrompt, true);
    assert_eq!(
        Story::default().render(&template, &context, &mut Variables::default(), ending),
        "A tinkerer.\n"
    );
}

#[test]
fn the_ending_follows_the_position_and_instruct_mode() {
    let rows = [
        (Position::InPrompt, true, Ending::Newline),
        (Position::InPrompt, false, Ending::AsIs),
        (Position::Nowhere, true, Ending::Newline),
        (Position::BeforePrompt, true, Ending::Newline),
        (Position::InChat, true, Ending::AsIs),
        (Position::InChat, false, Ending::AsIs),
    ];
    let wrong: Vec<String> = rows
        .iter()
        .filter_map(|&(position, instruct_newline, want)| {
            let got = Ending::of(position, instruct_newline);
            (got != want).then(|| format!("{position:?}, {instruct_newline}: {got:?} not {want:?}"))
        })
        .collect();
    report(&wrong, rows.len());

    let context = Context {
        description: "A tinkerer.".to_owned(),
        ..Context::default()
    };
    let template = Template::parse("{{description}}").unwrap();
    let story = Story::default();
    assert_eq!(
        story.render(
            &template,
            &context,
            &mut Variables::default(),
            Ending::Newline
        ),
        "A tinkerer.\n"
    );
    assert_eq!(
        story.render(&template, &context, &mut Variables::default(), Ending::AsIs),
        "A tinkerer."
    );
}

#[test]
fn a_name_the_parameters_carry_never_reaches_the_macro_engine() {
    let context = Context {
        char: "Bob".to_owned(),
        description: "A tinkerer.".to_owned(),
        ..Context::default()
    };
    let story = Story::default();
    let template = Template::parse("[{{wiBefore}}][{{charVersion}}]").unwrap();
    assert_eq!(
        story.render(&template, &context, &mut Variables::default(), Ending::AsIs),
        "[][]",
        "an empty parameter stays empty, and an empty macro resolves to nothing"
    );

    let versioned = Context {
        char_version: "2.1".to_owned(),
        ..context
    };
    assert_eq!(
        story.render(
            &template,
            &versioned,
            &mut Variables::default(),
            Ending::AsIs
        ),
        "[][2.1]",
        "{{charVersion}} is no story string parameter, so the macro engine answers it"
    );
}
