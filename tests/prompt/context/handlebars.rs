use serde_json::{Map, Value};
use taverne::prompt::template::context::handlebars::{Scope, Template};

use super::{read, report};

/// One recorded case's parameters. An unbound name writes itself, which is
/// what `record.mjs` registers as `helperMissing`, so a case shows where the
/// macro pass would run without pulling the macro engine into this table.
struct Params(Map<String, Value>);

impl Scope for Params {
    fn value(&self, name: &str) -> Option<&str> {
        self.0.get(name).and_then(Value::as_str)
    }

    fn unbound(&self, name: &str) -> String {
        format!("{{{{{name}}}}}")
    }
}

#[test]
fn the_subset_renders_what_handlebars_renders() {
    let recorded: Vec<Value> = serde_json::from_str(&read("golden/semantics.json")).unwrap();
    assert!(recorded.len() > 40, "{} cases", recorded.len());
    let wrong: Vec<String> = recorded
        .iter()
        .filter_map(|case| {
            let shows = case["name"].as_str().unwrap();
            let source = case["template"].as_str().unwrap();
            let want = case["expected"].as_str().unwrap();
            let params = Params(case["params"].as_object().unwrap().clone());
            match Template::parse(source) {
                Err(why) => Some(format!("{shows}\n  {source:?}\n  refused: {why}")),
                Ok(template) => {
                    let got = template.render(&params);
                    (got != want)
                        .then(|| format!("{shows}\n  {source:?}\n  want {want:?}\n  got  {got:?}"))
                }
            }
        })
        .collect();
    report(&wrong, recorded.len());
}

#[test]
fn an_unsupported_feature_is_an_error_that_names_it() {
    let rows = [
        ("{{#each rows}}{{/each}}", "#each"),
        ("{{#with a}}{{/with}}", "#with"),
        ("{{#foo a}}{{/foo}}", "#foo"),
        ("{{> partial}}", "a partial"),
        ("{{helper (other a)}}", "a subexpression"),
        ("{{#if a other=1}}{{/if}}", "a hash argument"),
        ("{{#each a as |one|}}{{/each}}", "a block parameter"),
        ("{{a.inner}}", "a path"),
        ("{{@root}}", "a data variable"),
        ("{{[a name]}}", "a segment literal"),
        ("{{#if \"a\"}}{{/if}}", "a literal argument"),
        ("{{& a}}", "{{& name}}"),
        ("{{^}}", "{{^}}"),
        ("{{^a}}{{/a}}", "an inverted section"),
        ("{{#if a}}Y{{else if b}}N{{/if}}", "a chained else"),
        ("{{{{raw}}}}{{a}}{{{{/raw}}}}", "a raw block"),
        ("{{a other}}", "an argument"),
    ];
    let wrong: Vec<String> = rows
        .iter()
        .filter_map(|&(source, feature)| match Template::parse(source) {
            Ok(_) => Some(format!("{source:?} is accepted, wanted {feature:?}")),
            Err(why) => {
                let said = why.to_string();
                (!said.contains(feature))
                    .then(|| format!("{source:?}\n  want {feature:?} in\n  {said:?}"))
            }
        })
        .collect();
    report(&wrong, rows.len());
}

#[test]
fn a_broken_template_says_what_is_broken() {
    let rows = [
        ("{{#if a}}Y", "never closes"),
        ("{{#if a}}Y{{/unless}}", "closes {{#if}} with {{/unless}}"),
        ("{{/if}}", "with no block to close"),
        ("{{else}}", "with no block to close"),
        ("{{#if}}Y{{/if}}", "{{#if}} names no field"),
        ("{{#if a b}}Y{{/if}}", "more than one argument to #if"),
        ("{{a", "never closes"),
        ("{{}}", "names no field"),
        ("{{#if a}}Y{{else}}N{{else}}M{{/if}}", "a second {{else}}"),
    ];
    let wrong: Vec<String> = rows
        .iter()
        .filter_map(|&(source, said)| match Template::parse(source) {
            Ok(_) => Some(format!("{source:?} is accepted, wanted {said:?}")),
            Err(why) => {
                let found = why.to_string();
                (!found.contains(said))
                    .then(|| format!("{source:?}\n  want {said:?} in\n  {found:?}"))
            }
        })
        .collect();
    report(&wrong, rows.len());
}

#[test]
fn every_shipped_story_string_parses() {
    let folder = super::fixture("presets");
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let wrong: Vec<String> = names
        .iter()
        .filter_map(|name| {
            let text = read(&format!("presets/{name}"));
            let preset = taverne::prompt::template::context::preset::Preset::parse(&text).unwrap();
            Template::parse(&preset.settings().story_string)
                .err()
                .map(|why| format!("{name}: {why}"))
        })
        .collect();
    report(&wrong, names.len());
}
