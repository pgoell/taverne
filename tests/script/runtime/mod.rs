mod data;
mod flow;
mod math;
mod pipes;
mod text;
mod vars;

use serde_json::{Map, Value as Json};
use taverne::api::state::Shared;
use taverne::extensions::script::commands::registry;
use taverne::extensions::script::parse::Flags;
use taverne::extensions::script::run::effect::{Abort, Event, Sink};
use taverne::extensions::script::run::error::Error;
use taverne::extensions::script::run::{Runtime, Setting, Site};
use taverne::prompt::macros::context::Context;
use taverne::prompt::macros::context::variables::Variables;
use taverne::store::data_dir::DataDir;

/// What one run left behind: the pipe or the failure, the events it sent, and
/// the two variable stores as it wrote them.
pub struct Ran {
    pub pipe: Result<String, Error>,
    pub events: Vec<Event>,
    pub variables: Variables,
}

/// Runs `script` with empty variables and no chat.
pub fn ran(script: &str) -> Ran {
    with(script, &Context::default(), Variables::default())
}

/// Runs `script` and answers the pipe it ends with.
pub fn pipe(script: &str) -> String {
    ran(script)
        .pipe
        .unwrap_or_else(|error| panic!("{script} should run: {error}"))
}

/// Runs `script` and answers why it stopped.
pub fn failure(script: &str) -> Error {
    ran(script).pipe.expect_err("the script should fail")
}

/// Runs `script` against `context` and `variables`.
pub fn with(script: &str, context: &Context, mut variables: Variables) -> Ran {
    let data = DataDir::open(&std::env::temp_dir()).expect("the data folder opens");
    let state = Shared::new(data, "http://127.0.0.1:1/api/v1");
    let registry = registry();
    let (out, mut events) = tokio::sync::mpsc::channel(256);
    let sink = Sink::new(out);
    let block = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let pipe = block.block_on(async {
        let mut runtime = Runtime::new(Setting {
            registry: &registry,
            variables: &mut variables,
            context,
            state: &state,
            sink: &sink,
            abort: Abort::default(),
            site: Site::default(),
            flags: Flags::default(),
        });
        runtime.script(script).await.map(|value| value.text())
    });
    let mut sent = Vec::new();
    while let Ok(event) = events.try_recv() {
        sent.push(event);
    }
    Ran {
        pipe,
        events: sent,
        variables,
    }
}

/// A chat variable store holding one name.
pub fn chat_variable(name: &str, value: Json) -> Variables {
    let mut held = Map::new();
    held.insert(name.to_owned(), value);
    Variables::new(Some(&held), None)
}
