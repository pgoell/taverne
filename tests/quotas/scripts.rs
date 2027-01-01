use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use axum::http::header;
use axum::routing::post;
use taverne::api::state::Shared;
use taverne::extensions::script::commands::registry;
use taverne::extensions::script::parse::Flags;
use taverne::extensions::script::run::effect::{Abort, Event as ScriptEvent, Sink};
use taverne::extensions::script::run::error::Error as ScriptError;
use taverne::extensions::script::run::{Runtime, Setting, Site};
use taverne::prompt::macros::context::Context;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::regex::pattern::Pattern;
use taverne::store::presets::default as seed_default;
use taverne::store::settings::file::Settings;
use taverne::store::settings::secrets::{OPENROUTER, Secrets};
use tokio::net::TcpListener;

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

#[tokio::test]
async fn slow_provider_call_does_not_trip_script_timeout_and_default_has_no_timeout() {
    let scratch = Scratch::new("script-slow-provider");
    let data = scratch.data();
    seed_default::seed(&data).unwrap();
    Settings::change::<_, taverne::store::settings::file::SettingsError>(&data, |settings| {
        settings.set(
            &["oai_settings", "chat_completion_source"],
            serde_json::json!("openrouter"),
        );
        settings.set(
            &["oai_settings", "openrouter_model"],
            serde_json::json!("slow/model"),
        );
        Ok(())
    })
    .unwrap();
    let mut secrets = Secrets::read(&data).unwrap();
    secrets.add(OPENROUTER, "sk-test-slow-provider", "test");
    secrets.save(&data).unwrap();

    assert_eq!(
        Shared::new(data.clone(), "http://127.0.0.1:1/api/v1")
            .script_budget()
            .timeout,
        None
    );

    let sse = concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"Once upon a slow model.\"}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
        "data: [DONE]\n\n",
    );
    let app = Router::new().route(
        "/api/v1/chat/completions",
        post(move || async move {
            tokio::time::sleep(Duration::from_millis(160)).await;
            ([(header::CONTENT_TYPE, "text/event-stream")], sse)
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let state = Shared::new(data, format!("http://{addr}/api/v1"))
        .with_script_timeout(Duration::from_millis(80));
    let reg = registry();
    let mut vars = Variables::default();
    let ctx = Context::default();
    let (tx, mut rx) = tokio::sync::mpsc::channel(64);
    let sink = Sink::new(tx);
    let mut runtime = Runtime::new(Setting {
        registry: &reg,
        variables: &mut vars,
        context: &ctx,
        state: &state,
        sink: &sink,
        abort: Abort::default(),
        site: Site::default(),
        flags: Flags::default(),
    });
    let pipe = runtime
        .script("/genraw Write a story | /echo {{pipe}}")
        .await
        .expect("slow provider await must not count against active script timeout");
    assert_eq!(pipe.text(), "Once upon a slow model.");
    let mut echoed = Vec::new();
    drop(sink);
    while let Some(event) = rx.recv().await {
        if let ScriptEvent::Effect(effect) = event
            && effect.command == "echo"
        {
            echoed.push(
                effect.data["unnamed"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            );
        }
    }
    assert_eq!(echoed, vec!["Once upon a slow model."]);
    server.abort();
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

/// What `script` ends with when it may be active for `limit`.
async fn timed(label: &str, limit: Duration, script: &str) -> Result<String, ScriptError> {
    let scratch = Scratch::new(label);
    let reg = registry();
    let state = Shared::new(scratch.data(), "http://127.0.0.1:1/api/v1").with_script_timeout(limit);
    let mut vars = Variables::default();
    let ctx = Context::default();
    let sink = Sink::detached();
    let mut runtime = Runtime::new(Setting {
        registry: &reg,
        variables: &mut vars,
        context: &ctx,
        state: &state,
        sink: &sink,
        abort: Abort::default(),
        site: Site::default(),
        flags: Flags::default(),
    });
    runtime.script(script).await.map(|pipe| pipe.text())
}

#[tokio::test]
async fn a_last_command_that_outlasts_the_timeout_fails_the_run() {
    let limit = Duration::from_millis(20);
    let late = Err(ScriptError::TimedOut { limit_ms: 20 });

    assert_eq!(timed("script-late-delay", limit, "/delay 45").await, late);
    let busy = format!("/test pattern=\"/(?:(?=a)a+)+b/\" {}!", "a".repeat(30));
    assert_eq!(timed("script-late-command", limit, &busy).await, late);
}
