use std::sync::Arc;

use serde_json::Value as Json;

use super::{Command, given, settings};
use crate::extensions::script::commands::{Act, Arg, Call, Kind};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::extensions::script::tools::{Actions, Scripted, bound};
use crate::prompt::build::tools::set::Action;
use crate::prompt::build::tools::set::Tools;
use crate::provider::backend::{Tool, ToolCall};

/// The tools the model may call: what is on offer, registering one whose
/// action is a closure, and calling one by hand.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["tools-list", "tool-list"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Now(list),
    },
    Command {
        names: &["tools-register", "tool-register"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("name").needed(),
            Arg::text("description").needed(),
            Arg::text("parameters").of(Kind::Dictionary).needed(),
            Arg::text("displayName"),
            Arg::text("stealth").of(Kind::Bool),
            Arg::text("shouldRegister").of(Kind::Closure),
        ],
        act: Act::Now(register),
    },
    Command {
        names: &["tools-unregister", "tool-unregister"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(unregister),
    },
    Command {
        names: &["tools-invoke", "tool-invoke"],
        shape: Shape::WHOLE,
        named: &[Arg::text("parameters").of(Kind::Dictionary)],
        act: Act::Later(|call| Box::pin(invoke(call))),
    },
];

/// `/tools-list` answers every tool the model is told of, in the OpenAI
/// function JSON format: the dice tool, the endpoints the settings list, and
/// the ones a script registered.
///
/// SillyTavern's `return=` says whether to answer the list, show it in a
/// popup or write it into the chat. taverne's runtime has no popup, so the
/// list is the answer either way.
///
/// A group chat can offer the model no tool a script registered, so the list
/// holds none there: it is what this chat offers, not what is registered.
fn list(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let offered = Tools::read(&settings(call)?, actions(call)).listed();
    Ok(Value::Text(Json::Array(offered).to_string()))
}

/// `/tools-register name=Echo description=… parameters={{var::schema}}
/// {: /echo {{var::arg.message}} :}` registers a tool the model may call. Its
/// arguments arrive in the closure as variables under `arg.`, as
/// SillyTavern's `assignNestedVariables` binds them. It answers nothing.
///
/// `formatMessage=` is taken and left unused: SillyTavern runs it to word the
/// "invoking tool" message it shows while the tool runs, and taverne tells
/// its client of a call once the call is over.
fn register(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let Some(action) = call.first().as_closure().cloned() else {
        return Err(Error::refused(
            "/tools-register needs a closure to run when the tool is called",
        ));
    };
    if call.named.is_on("stealth") {
        return Err(Error::refused(
            "stealth=on is not supported: taverne keeps every tool call in the chat and asks the model again",
        ));
    }
    if call.named.has("shouldRegister") {
        return Err(Error::refused(
            "shouldRegister= is not supported: taverne settles which tools to offer while it builds the prompt, where no script runs",
        ));
    }
    let name = wanted(call, "name")?;
    let description = wanted(call, "description")?;
    let parameters = wanted(call, "parameters")?;
    let parameters: Json = serde_json::from_str(&parameters)
        .map_err(|error| Error::refused(format!("parameters= is not JSON: {error}")))?;
    if !parameters.is_object() {
        return Err(Error::refused("parameters= is not a JSON schema object"));
    }
    call.run.state().tools().add(Scripted {
        tool: Tool {
            name,
            description,
            parameters,
        },
        display_name: call.named.text("displayName").unwrap_or_default(),
        action,
    });
    Ok(Value::default())
}

/// `/tools-unregister Echo` takes that tool back off the list. It answers
/// nothing, also for a name no tool carries, as SillyTavern's does.
fn unregister(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let Some(name) = given(call) else {
        return Err(Error::refused("/tools-unregister needs the name of a tool"));
    };
    let _held = call.run.state().tools().remove(name.trim());
    Ok(Value::default())
}

/// `/tools-invoke parameters={"message":"hi"} Echo` calls that tool here and
/// now and answers its result, which is how a script tries one out without
/// the model.
///
/// A tool a script registered runs in this run, so it sees the variables this
/// run has written. The dice tool and an endpoint run as a reply runs them.
async fn invoke(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let Some(name) = given(call) else {
        return Err(Error::refused("/tools-invoke needs the name of a tool"));
    };
    let name = name.trim().to_owned();
    let written = call.named.text("parameters").unwrap_or_default();
    let arguments: Json = if written.trim().is_empty() {
        Json::Object(serde_json::Map::new())
    } else {
        serde_json::from_str(&written)
            .map_err(|error| Error::refused(format!("parameters= is not JSON: {error}")))?
    };
    if let Some(action) = call.run.state().tools().action(&name) {
        let finished = call
            .enter(&Value::Closure(action), bound(&arguments), Vec::new())
            .await?;
        return Ok(finished.pipe);
    }
    let tools = Tools::read(&settings(call)?, None).with_policy(call.run.state().outbound_policy());
    let ran = call
        .run
        .sink()
        .pause(tools.run(
            &ToolCall {
                id: String::new(),
                name,
                arguments: written,
            },
            call.run.context().random_seed,
        ))
        .await;
    match ran.error {
        Some(error) => Err(Error::refused(error)),
        None => Ok(Value::Text(ran.invocation.result)),
    }
}

/// What runs a registered tool, in the chat this run belongs to, and `None`
/// in a group chat, which can offer the model none.
fn actions(call: &Call<'_, '_>) -> Option<Arc<dyn Action>> {
    let site = call.run.site();
    let card = site.card.as_deref()?;
    Some(Arc::new(Actions::new(call.run.state(), card, &site.chat)))
}

/// The argument SillyTavern's `/tools-register` demands, refused when it is
/// missing or empty.
fn wanted(call: &Call<'_, '_>, name: &str) -> Result<String, Error> {
    call.named
        .text(name)
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .ok_or_else(|| Error::refused(format!("/tools-register needs {name}=")))
}
