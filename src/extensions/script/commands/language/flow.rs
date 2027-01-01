use std::sync::Arc;
use std::time::Duration;

use super::compare::{comparison, holds, operands};
use crate::extensions::script::commands::{Act, Answer, Arg, Call, Command, Kind, is_off};
use crate::extensions::script::parse::{self, Shape};
use crate::extensions::script::quick_replies::{self, sets};
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::{self, Value};

/// How many passes a loop takes without `guard=off`, SillyTavern's `MAX_LOOPS`.
const MAX_LOOPS: usize = 100;

/// How long `/delay` waits between two looks at the abort signal, so that a
/// long wait still ends when the run is stopped.
const SLICE: Duration = Duration::from_millis(50);

const GUARD: Arg = Arg::text("guard").of(Kind::Bool);

/// Flow control and the calls: what runs, how often, and when the run stops.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["abort"],
        shape: Shape::WHOLE,
        named: &[Arg::text("quiet").of(Kind::Bool)],
        act: Act::Now(abort),
    },
    Command {
        names: &["pass", "return"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(pass),
    },
    Command {
        names: &["delay", "wait", "sleep"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(delay),
    },
    Command {
        names: &["if"],
        shape: Shape::SPLIT,
        named: &comparison(Arg::text("else").of(Kind::Closure)),
        act: Act::Later(iff),
    },
    Command {
        names: &["while"],
        shape: Shape::SPLIT,
        named: &comparison(GUARD),
        act: Act::Later(whilst),
    },
    Command {
        names: &["times"],
        shape: Shape::split_count(1),
        named: &[GUARD],
        act: Act::Later(times),
    },
    Command {
        names: &["run", "call", "exec"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(run),
    },
];

/// `/abort [reason]`: ends the whole run. `quiet=false` asks the client to
/// show the reason.
fn abort(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let reason = call.text();
    let reason = if reason.is_empty() {
        "/abort command executed".to_owned()
    } else {
        reason
    };
    let quiet = !call.named.text("quiet").is_some_and(|given| is_off(&given));
    call.run.abort().stop(reason, quiet);
    Ok(Value::default())
}

/// `/pass value`: hands its argument on unchanged.
fn pass(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    if call.unnamed.len() > 1 {
        return Err(Error::refused("/pass does not support multiple closures"));
    }
    Ok(call.first())
}

/// `/delay 1000`: waits that many milliseconds.
fn delay<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    let amount = value::number(&call.text()).unwrap_or_default();
    Box::pin(async move {
        let mut left = Duration::from_secs_f64((amount.max(0.0) / 1000.0).min(86_400.0));
        while !left.is_zero() {
            if let Some(stopped) = call.run.abort().failure() {
                return Err(stopped);
            }
            call.run.check_timeout()?;
            let slice = left
                .min(SLICE)
                .min(call.run.remaining().unwrap_or(Duration::MAX));
            tokio::time::sleep(slice).await;
            left -= slice;
        }
        Ok(Value::default())
    })
}

/// `/if left=… rule=… right=… {: … :} else={: … :}`: runs one branch.
fn iff<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let (left, right, rule) = operands(call);
        let met = holds(rule.as_deref(), left.as_ref(), right.as_ref())?;
        if met {
            let Some(branch) = branch(&call.unnamed) else {
                return Ok(Value::default());
            };
            return take(call, &branch).await;
        }
        let Some(other) = call.named.get("else").cloned() else {
            return Ok(Value::default());
        };
        if other.as_closure().is_none() && other.text().is_empty() {
            return Ok(Value::default());
        }
        take(call, &other).await
    })
}

/// `/while left=… rule=… right=… {: … :}`: runs the body while the rule holds.
fn whilst<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let passes = passes(call);
        let Some(body) = branch(&call.unnamed) else {
            return Ok(Value::default());
        };
        let mut last = None;
        for _ in 0..passes {
            let (left, right, rule) = operands(call);
            if !holds(rule.as_deref(), left.as_ref(), right.as_ref())? {
                break;
            }
            let (value, broke) = pass_over(call, &body, Vec::new()).await?;
            last = Some(value);
            if broke {
                break;
            }
        }
        Ok(last.unwrap_or_default())
    })
}

/// `/times 3 {: … :}`: runs the body that many times, counting in
/// `{{timesIndex}}` from zero.
fn times<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let passes = passes(call).min(whole(value::number(&call.first().text())));
        let body = call.unnamed.get(1).cloned();
        let Some(body) = body else {
            return Ok(Value::default());
        };
        let mut last = None;
        for index in 0..passes {
            let counter = vec![("timesIndex".to_owned(), Value::Text(index.to_string()))];
            let (value, broke) = match body.as_closure() {
                Some(_) => pass_over(call, &body, counter).await?,
                None => {
                    let text = body.text().replace("{{timesIndex}}", &index.to_string());
                    let finished = sub_script(call, &text).await?;
                    (finished.0, finished.1)
                }
            };
            last = Some(value);
            if broke {
                break;
            }
        }
        Ok(last.unwrap_or_default())
    })
}

/// `/run name`, `/run {: … :}` and the `/:name` shorthand: calls a closure,
/// passing every named argument the closure declares.
///
/// A name no scope in the chain holds is a quick reply's, which the call runs
/// with its named arguments as that reply's `arg::<key>` macros, as
/// `runCallback` falls through to `executeQuickReplyByName`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/slash-commands.js#L4251>).
fn run<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let given = call.first();
        if given.as_closure().is_some() {
            return Ok(call.enter(&given, Vec::new(), Vec::new()).await?.pipe);
        }
        let name = given.text();
        if name.is_empty() {
            return Err(Error::refused("no name provided for /run"));
        }
        let scope = call.scope;
        if !call.run.scopes().exists(scope, &name) {
            return quick_reply(call, name.trim()).await;
        }
        let held = call
            .run
            .scopes()
            .get(scope, &name, None)
            .map_err(|_| Error::refused(format!("no such closure: \"{name}\"")))?;
        let Some(closure) = held.as_closure().cloned() else {
            return Err(Error::refused(format!("\"{name}\" is not callable")));
        };
        let provided = declared(&closure, call);
        Ok(call
            .run
            .call(closure, Some(scope), provided, Vec::new())
            .await?
            .pipe)
    })
}

/// The quick reply `name` names, run with the call's named arguments, and the
/// same failure SillyTavern wraps a run of one in.
async fn quick_reply(call: &mut Call<'_, '_>, name: &str) -> Result<Value, Error> {
    let state = call.run.state().clone();
    let site = call.run.site().clone();
    let found = sets::named(&state, &site, name)
        .and_then(|found| {
            found.ok_or_else(|| Error::refused(format!("No Quick Reply found for \"{name}\".")))
        })
        .map_err(|error| {
            Error::refused(format!("Error running Quick Reply \"{name}\": {error}"))
        })?;
    let args = call.named.all().to_vec();
    quick_replies::run::inside(call, &found, args).await
}

/// The arguments the call gives that the closure declares a parameter for,
/// which are the only ones SillyTavern's `/run` passes on.
fn declared(closure: &parse::Closure, call: &Call<'_, '_>) -> Vec<(String, Value)> {
    closure
        .arguments
        .iter()
        .filter_map(|parameter| {
            let given = call.named.get(&parameter.name)?;
            Some((parameter.name.clone(), given.clone()))
        })
        .collect()
}

/// A repeat count as a number of passes, capped so that one `/times` cannot
/// hold the server for the rest of the day.
fn whole(repeats: Option<f64>) -> usize {
    let asked = repeats.unwrap_or_default();
    if !asked.is_finite() || asked <= 0.0 {
        return 0;
    }
    let capped = asked.min(1e9) as u64;
    usize::try_from(capped).unwrap_or(0)
}

/// How many passes a loop takes: a hundred, or as many as asked with
/// `guard=off`.
fn passes(call: &Call<'_, '_>) -> usize {
    if call.named.is_off("guard") {
        usize::MAX
    } else {
        MAX_LOOPS
    }
}

/// The branch or the body of a loop: the closure it was given, or the
/// subcommands it was given as text.
fn branch(unnamed: &[Value]) -> Option<Value> {
    let first = unnamed.first()?;
    if first.as_closure().is_some() {
        return Some(first.clone());
    }
    let text = unnamed
        .iter()
        .map(Value::text)
        .collect::<Vec<_>>()
        .join(" ");
    (!text.is_empty()).then_some(Value::Text(text))
}

/// One pass of a loop: the body's pipe, and whether a `/break` left it.
async fn pass_over(
    call: &mut Call<'_, '_>,
    body: &Value,
    macros: Vec<(String, Value)>,
) -> Result<(Value, bool), Error> {
    if body.as_closure().is_some() {
        let finished = call.enter(body, Vec::new(), macros).await?;
        return Ok((finished.pipe, finished.broke));
    }
    sub_script(call, &body.text()).await
}

/// Runs a branch, whether it is a closure or subcommands as text.
async fn take(call: &mut Call<'_, '_>, branch: &Value) -> Result<Value, Error> {
    if branch.as_closure().is_some() {
        return Ok(call.enter(branch, Vec::new(), Vec::new()).await?.pipe);
    }
    Ok(sub_script(call, &branch.text()).await?.0)
}

/// Runs subcommands written as text, as SillyTavern's `executeSubCommands`
/// does: a quoted argument loses its quotes, and the commands run in a scope
/// under the caller's.
async fn sub_script(call: &mut Call<'_, '_>, text: &str) -> Result<(Value, bool), Error> {
    let text = text
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(text);
    let closure = parse::parse(text, call.flags, call.run.registry())?;
    let scope = call.scope;
    let finished = call
        .run
        .call(Arc::new(closure), Some(scope), Vec::new(), Vec::new())
        .await?;
    Ok((finished.pipe, finished.broke))
}
