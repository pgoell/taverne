//! Running a quick reply, and taking the closures of one into a run.

use super::super::run;
use super::{missing, site, store};
use crate::extensions::script::commands::{Act, Answer, Arg, Call, Command};
use crate::extensions::script::parse::{self, Closure, Shape};
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;

/// `/qr` and `/import`.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["qr"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(press),
    },
    Command {
        names: &["import"],
        shape: Shape::SPLIT,
        named: &[Arg::text("from").needed()],
        act: Act::Now(import),
    },
];

/// `/qr 2`, `/qr Greet` and `/qr MySet.Greet`: runs a quick reply.
///
/// SillyTavern's takes the number alone, counted from zero over the replies
/// of the global and the chat's own sets
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/api/QuickReplyApi.js#L60>).
/// Anything else is read as a name, the way `/run` reads one, since a client
/// knows the button it drew by its label while the number the lists' order
/// gives it moves as the lists change.
///
/// Every named argument reaches the script as an `arg::<key>` macro.
fn press<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let wanted = call.text().trim().to_owned();
        if wanted.is_empty() {
            return Err(Error::refused(
                "/qr needs the number or the label of a quick reply",
            ));
        }
        let state = call.run.state().clone();
        let site = site(call);
        let found = match wanted.parse::<usize>() {
            Ok(index) => store::at(&state, &site, index)?,
            Err(_) => store::named(&state, &site, &wanted)?,
        };
        let Some(found) = found else {
            return Ok(missing());
        };
        let args = call.named.all().to_vec();
        run::inside(call, &found, args).await
    })
}

/// `/import from=Library.Helpers foo bar as baz`: takes closures another
/// quick reply holds into this scope.
///
/// Only a closure the other reply's script assigns to a scope variable with
/// `/let` or `/var` can be taken, which is how a set ships a library of
/// functions
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/SlashCommandHandler.js#L648>).
fn import(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let Some(from) = call.named.text("from") else {
        return Err(Error::refused("/import requires from= to be set."));
    };
    let asked: Vec<String> = call
        .unnamed
        .iter()
        .map(Value::text)
        .filter(|name| !name.trim().is_empty())
        .collect();
    if asked.is_empty() {
        return Err(Error::refused(
            "/import requires the unnamed argument to be set.",
        ));
    }
    let state = call.run.state().clone();
    let site = site(call);
    let found = store::named(&state, &site, &from)?
        .ok_or_else(|| Error::refused(format!("No Quick Reply found for \"{from}\".")))?;
    let closure = parse::parse(&found.reply.message, call.flags, call.run.registry())?;
    let held = library(&closure);
    for (wanted, under) in renamed(&asked) {
        let picked = held
            .iter()
            .find(|(name, _)| *name == wanted)
            .map(|(_, value)| value.clone())
            .ok_or_else(|| {
                Error::refused(format!(
                    "No scoped closure named \"{wanted}\" found in \"{from}\""
                ))
            })?;
        let scope = call.scope;
        if call
            .run
            .scopes()
            .declare(scope, &under, picked.clone())
            .is_err()
        {
            let _held = call.run.scopes().set(scope, &under, picked, None, None);
        }
    }
    Ok(Value::default())
}

/// What each asked-for name is taken as: itself, or the name after its `as`.
fn renamed(asked: &[String]) -> Vec<(String, String)> {
    let mut taken = Vec::new();
    let mut at = 0;
    while at < asked.len() {
        let wanted = asked[at].clone();
        let under = match asked.get(at + 1).zip(asked.get(at + 2)) {
            Some((joiner, under)) if joiner == "as" => {
                at += 2;
                under.clone()
            }
            _ => wanted.clone(),
        };
        taken.push((wanted, under));
        at += 1;
    }
    taken
}

/// The closures a script holds under a name: every `/let` and `/var` step
/// whose value is a closure, by the name it writes, which is its `key=` or
/// its first unnamed argument.
fn library(closure: &Closure) -> Vec<(String, Value)> {
    closure
        .executors
        .iter()
        .filter(|step| ["let", "var"].contains(&step.name.as_str()))
        .filter_map(
            |step| match step.named.iter().find(|arg| arg.name == "key") {
                Some(key) => {
                    let name = text_of(key.value.as_ref()?)?;
                    Some((name, closure_of(step.unnamed.first()?)?))
                }
                None => {
                    let name = text_of(step.unnamed.first()?)?;
                    Some((name, closure_of(step.unnamed.get(1)?)?))
                }
            },
        )
        .collect()
}

fn text_of(value: &parse::Value) -> Option<String> {
    match value {
        parse::Value::Text { text, .. } => Some(text.clone()),
        parse::Value::Closure(_) => None,
    }
}

fn closure_of(value: &parse::Value) -> Option<Value> {
    match value {
        parse::Value::Closure(held) => Some(Value::Closure(held.clone().into())),
        parse::Value::Text { .. } => None,
    }
}
