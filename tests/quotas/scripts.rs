use std::sync::Arc;
use std::time::{Duration, Instant};

use taverne::api::state::Shared;
use taverne::extensions::script::commands::registry;
use taverne::extensions::script::parse::Flags;
use taverne::extensions::script::run::effect::{Abort, Event as ScriptEvent, Sink};
use taverne::extensions::script::run::error::Error as ScriptError;
use taverne::extensions::script::run::{Runtime, Setting, Site};
use taverne::prompt::macros::context::Context;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::regex::pattern::Pattern;

use crate::Scratch;

#[tokio::test]
async fn script_step_and_timeout_budgets_stop_runaway_loops_and_pause_for_input() {
    let scratch = Scratch::new("script-budget");
    let reg = registry();

    let state_steps = Shared::new(scratch.data(), "http://127.0.0.1:1/api/v1")
        .with_max_script_steps(40)
        .with_script_timeout(Duration::from_secs(5));
    let mut vars = Variables::default();
    let ctx = Context::default();
    let (tx, _rx) = tokio::sync::mpsc::channel(64);
    let sink = Sink::new(tx);
    let mut runtime = Runtime::new(Setting {
        registry: &reg,
        variables: &mut vars,
        context: &ctx,
        state: &state_steps,
        sink: &sink,
        abort: Abort::default(),
        site: Site::default(),
        flags: Flags::default(),
    });
    let err = runtime
        .script("/while guard=off left=1 rule=eq right=1 {: /pass 1 :}")
        .await
        .unwrap_err();
    assert_eq!(err, ScriptError::StepLimitExceeded { limit: 40 });

    let mut runtime_empty = Runtime::new(Setting {
        registry: &reg,
        variables: &mut vars,
        context: &ctx,
        state: &state_steps,
        sink: &sink,
        abort: Abort::default(),
        site: Site::default(),
        flags: Flags::default(),
    });
    let err = runtime_empty
        .script("/while guard=off left=1 rule=eq right=1 {: :}")
        .await
        .unwrap_err();
    assert_eq!(err, ScriptError::StepLimitExceeded { limit: 40 });

    let state_timeout = Shared::new(scratch.data(), "http://127.0.0.1:1/api/v1")
        .with_max_script_steps(100_000)
        .with_script_timeout(Duration::from_millis(80));
    let started = Instant::now();
    let mut runtime_slow = Runtime::new(Setting {
        registry: &reg,
        variables: &mut vars,
        context: &ctx,
        state: &state_timeout,
        sink: &sink,
        abort: Abort::default(),
        site: Site::default(),
        flags: Flags::default(),
    });
    let err = runtime_slow.script("/delay 5000").await.unwrap_err();
    assert_eq!(err, ScriptError::TimedOut { limit_ms: 80 });
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "timeout took {:?}",
        started.elapsed()
    );

    let (tx, mut rx) = tokio::sync::mpsc::channel(64);
    let interactive_sink = Sink::new(tx);
    let answers = Arc::clone(interactive_sink.answers());
    let responder = tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            if let ScriptEvent::Effect(effect) = event
                && let Some(ticket) = effect.answer
            {
                tokio::time::sleep(Duration::from_millis(120)).await;
                answers.answer(ticket, "hello".to_owned());
            }
        }
    });
    let mut runtime_interactive = Runtime::new(Setting {
        registry: &reg,
        variables: &mut vars,
        context: &ctx,
        state: &state_timeout,
        sink: &interactive_sink,
        abort: Abort::default(),
        site: Site::default(),
        flags: Flags::default(),
    });
    let pipe = runtime_interactive
        .script("/input prompt | /pass {{pipe}}")
        .await
        .expect("suspended user input time must not count against active timeout");
    assert_eq!(pipe.text(), "hello");
    drop(interactive_sink);
    responder.await.unwrap();
}

#[test]
fn redos_regex_pattern_fails_fast_under_step_limit() {
    let pattern = Pattern::parse("/(?:(?=a)a+)+b/").expect("pattern parses");
    let hostile = format!("{}!", "a".repeat(30));
    let started = Instant::now();
    assert!(!pattern.test(&hostile));
    assert!(pattern.replace_in(&hostile, "x").is_none());
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "ReDoS pattern took {:?}",
        started.elapsed()
    );
}
