use std::ops::Range;
use std::time::Duration;

use taverne::api::state::Shared;
use taverne::extensions::script::commands::{Registry, registry};
use taverne::extensions::script::parse::{self, Closure, Flags, Value};
use taverne::extensions::script::run::effect::{Abort, Sink};
use taverne::extensions::script::run::error::Error;
use taverne::extensions::script::run::{Runtime, Setting, Site};
use taverne::prompt::macros::context::Context;
use taverne::prompt::macros::context::variables::Variables;
use taverne::store::data_dir::DataDir;

use crate::{Dice, PATIENCE, soon};

const PIECES: &[&str] = &[
    "/echo ",
    "/pass ",
    "/let x ",
    "/var x ",
    "/run ",
    "/times 3 ",
    "/if left=1 right=1 ",
    "/:x ",
    "/break ",
    "/while left=1 right=1 guard=off ",
    "/abort ",
    "{:",
    ":}",
    ":}()",
    " | ",
    "||",
    "{{pipe}}",
    "{{var::x}}",
    "{{",
    "}}",
    "\"",
    "[",
    "]",
    "\\",
    "/*",
    "*|",
    "// ",
    "else=",
    "a=1 ",
    " ",
    "\n",
    "word",
    "é",
    "/parser-flag STRICT_ESCAPING on | ",
];

/// Steps that read and write, loop and nest, and end when their budget does.
const STEPS: &[&str] = &[
    "/let key=x {{pipe}}{{pipe}}a",
    "/var key=x {{var::x}}{{var::x}}",
    "/pass {{var::x}}",
    "/setvar key=n {{getvar::n}}{{getvar::n}}b",
    "/getvar n",
    "/delay 15",
    "/replace pattern=a replacer={{getvar::n}} {{var::x}}",
    "/replace mode=regex pattern=\"/(a+)+c/g\" replacer=$0$0 {{var::x}}",
    "/closure-deserialize /pass 1",
    "/break {{pipe}}",
];

fn closures<'a>(closure: &'a Closure, found: &mut Vec<&'a Closure>) {
    let named = closure.executors.iter().flat_map(|step| &step.named);
    let values = closure
        .arguments
        .iter()
        .chain(named)
        .filter_map(|argument| argument.value.as_ref())
        .chain(closure.executors.iter().flat_map(|step| &step.unnamed));
    for value in values {
        if let Value::Closure(inner) = value {
            found.push(inner);
            closures(inner, found);
        }
    }
}

/// A script of `STEPS` with closures in closures, `depth` of them at most.
fn nested(dice: &mut Dice, depth: usize) -> String {
    let count = 1 + dice.below(4);
    let steps: Vec<String> = (0..count)
        .map(|_| {
            if depth == 0 || dice.below(3) == 0 {
                return dice.of(STEPS).to_owned();
            }
            let inner = nested(dice, depth - 1);
            match dice.below(5) {
                0 => format!("/run {{: {inner} :}}"),
                1 => format!("/times {} {{: {inner} :}}", dice.below(9)),
                2 => format!("/while guard=off left=1 rule=eq right=1 {{: {inner} :}}"),
                3 => format!("/if left=1 rule=eq right=2 else={{: {inner} :}} {{: :}}"),
                _ => format!("/pass {{: {inner} :}}()"),
            }
        })
        .collect();
    steps.join(" | ")
}

/// Runs `script` for two hundred steps or `limit` at most.
fn running(registry: &Registry, script: &str, limit: Duration) -> Result<String, Error> {
    let data = DataDir::open(&std::env::temp_dir()).expect("the data folder opens");
    let state = Shared::new(data, "http://127.0.0.1:1/api/v1")
        .with_max_script_steps(200)
        .with_script_timeout(limit);
    let block = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let mut variables = Variables::default();
    let context = Context::default();
    let sink = Sink::detached();
    block.block_on(async {
        let mut runtime = Runtime::new(Setting {
            registry,
            variables: &mut variables,
            context: &context,
            state: &state,
            sink: &sink,
            abort: Abort::default(),
            site: Site::default(),
            flags: Flags::default(),
        });
        runtime.script(script).await.map(|pipe| pipe.text())
    })
}

/// The places of the macros in `text`, each found by reading on from where it
/// opens, which is what the parser's one pass has to agree with.
fn macros_of(text: &[char]) -> Vec<Range<usize>> {
    let pair = |at: usize, wanted: char| text[at..].iter().take(2).all(|char| *char == wanted);
    let mut found = Vec::new();
    let mut start = 0;
    while start + 1 < text.len() {
        if !pair(start, '{') {
            start += 1;
            continue;
        }
        let (mut at, mut depth) = (start + 2, 1);
        while at + 1 < text.len() && depth > 0 {
            if pair(at, '{') {
                depth += 1;
                at += 2;
            } else if pair(at, '}') {
                depth -= 1;
                at += 2;
            } else {
                at += 1;
            }
        }
        found.push(start..if depth == 0 { at } else { text.len() });
        start += 2;
    }
    found
}

#[test]
fn malformed_scripts_are_read_without_a_panic() {
    let known = registry();
    let mut read = 0;
    for seed in 0..4_000 {
        let mut dice = Dice::new(seed);
        let text = dice.text(PIECES, 24);

        let parsed = soon(&format!("seed {seed}, {text:?}"), || {
            parse::parse(&text, Flags::default(), &known)
        });

        if let Ok(script) = parsed {
            read += 1;
            assert_eq!(script.raw_text(), text, "seed {seed}");
        }
    }
    assert!(read > 400, "only {read} scripts were any good");
}

#[test]
fn long_malformed_scripts_are_read_in_time() {
    let known = registry();
    for seed in 0..60 {
        let mut dice = Dice::new(seed);
        let unit = dice.text(PIECES, 3);
        let text = format!("/echo {}", unit.repeat(40_000 / unit.len().max(1)));
        for strict_escaping in [false, true] {
            let flags = Flags {
                strict_escaping,
                ..Flags::default()
            };
            soon(&format!("seed {seed}, {unit:?} repeated"), || {
                drop(parse::parse(&text, flags, &known));
            });
        }
    }
}

#[test]
fn macros_are_marked_where_reading_on_from_each_finds_its_end() {
    let known = registry();
    for seed in 0..3_000 {
        let mut dice = Dice::new(seed);
        let text = dice.text(&["{", "}", "{{", "}}", "a"], 24);
        if text.is_empty() {
            continue;
        }
        let script = parse::parse(&format!("/echo {text}"), Flags::default(), &known)
            .unwrap_or_else(|error| panic!("seed {seed}, {text:?}: {error}"));
        let Value::Text { macros, .. } = &script.executors[0].unnamed[0] else {
            panic!("seed {seed}: expected text");
        };
        let chars: Vec<char> = text.chars().collect();
        let wanted: Vec<_> = macros_of(&chars)
            .into_iter()
            .map(|found| found.start + 6..found.end + 6)
            .collect();

        assert_eq!(macros, &wanted, "seed {seed}, {text:?}");
    }
}

#[test]
fn nested_closures_keep_their_source_and_end_within_their_budget() {
    let known = registry();
    let mut outcomes = [0; 3];
    for seed in 0..150 {
        let mut dice = Dice::new(seed);
        let depth = 1 + dice.below(5);
        let text = nested(&mut dice, depth);
        let script = parse::parse(&text, Flags::default(), &known)
            .unwrap_or_else(|error| panic!("seed {seed}, {text:?}: {error}"));
        let chars: Vec<char> = text.chars().collect();
        let mut inner = Vec::new();
        closures(&script, &mut inner);
        for closure in inner {
            let written: String = chars[closure.span.clone()].iter().collect();
            let wanted = written
                .trim_end_matches("()")
                .strip_prefix("{:")
                .and_then(|rest| rest.strip_suffix(":}"));
            assert_eq!(Some(closure.raw_text().as_str()), wanted, "seed {seed}");
        }

        let ended = soon(&format!("seed {seed}, {text:?}"), || {
            running(&known, &text, Duration::from_millis(40))
        });

        match ended {
            Ok(_) | Err(Error::Refused { .. }) => outcomes[0] += 1,
            Err(Error::StepLimitExceeded { limit: 200 }) => outcomes[1] += 1,
            Err(Error::TimedOut { limit_ms: 40 }) => outcomes[2] += 1,
            Err(other) => panic!("seed {seed}, {text:?}: {other}"),
        }
    }
    assert!(outcomes.iter().all(|count| *count > 0), "{outcomes:?}");
}

#[test]
fn a_long_text_in_many_closures_is_read_and_run_in_time() {
    let known = registry();
    let long = "a".repeat(200_000);
    let depth = 60;
    let text = format!(
        "{}/pass {long}{}",
        "/run {: ".repeat(depth),
        " :}".repeat(depth)
    );

    let ended = soon("sixty closures", || running(&known, &text, PATIENCE));

    assert_eq!(ended.expect("it runs").len(), long.len());
}

#[test]
fn macros_opened_in_one_another_are_marked_in_one_pass() {
    let known = registry();
    let text = format!("/echo {}", "{{".repeat(60_000));

    let script = soon("the macros", || {
        parse::parse(&text, Flags::default(), &known).unwrap()
    });

    let Value::Text { macros, .. } = &script.executors[0].unnamed[0] else {
        panic!("expected text");
    };
    assert_eq!(macros.len(), 60_000);
}
