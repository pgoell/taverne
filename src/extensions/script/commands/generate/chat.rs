//! The generations the chat keeps, and the command that stops one under way.

use super::{asking, refused, site, taken};
use crate::api::routes::chats::reply::{Kind, generate, interrupt};
use crate::extensions::script::commands::{Act, Answer, Arg, Call, Command, Kind as ArgKind};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;

/// The generations a chat keeps a message of, and `/stop`.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["trigger"],
        shape: Shape::WHOLE,
        named: &[Arg::text("await").of(ArgKind::Bool)],
        act: Act::Later(trigger),
    },
    Command {
        names: &["continue", "cont"],
        shape: Shape::WHOLE,
        named: &[Arg::text("await").of(ArgKind::Bool)],
        act: Act::Later(carry_on),
    },
    Command {
        names: &["regenerate", "regen"],
        shape: Shape::NONE,
        named: &[Arg::text("await").of(ArgKind::Bool)],
        act: Act::Later(regenerate),
    },
    Command {
        names: &["impersonate", "imp"],
        shape: Shape::WHOLE,
        named: &[Arg::text("await").of(ArgKind::Bool)],
        act: Act::Later(impersonate),
    },
    Command {
        names: &["stop", "generate-stop"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Now(stop),
    },
];

/// `/trigger`: adds a reply to the chat.
///
/// SillyTavern's takes a group member's index or name, which waits on a
/// group's replies reaching a script at all, so a value given here is
/// ignored, as SillyTavern ignores one outside a group.
fn trigger<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move { run(call, Kind::Send).await })
}

/// `/continue`: adds to the chat's last message.
///
/// SillyTavern's takes a prompt to nudge the continuation with, which it
/// sends as a quiet prompt. The prompt builder carries an instruction for a
/// quiet reply alone, so a prompt given here is refused rather than dropped.
fn carry_on<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        no_nudge(call)?;
        run(call, Kind::Continue).await
    })
}

/// `/regenerate`: asks for the chat's last reply again.
fn regenerate<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move { run(call, Kind::Regenerate).await })
}

/// `/impersonate`: writes the user's next message with the model.
///
/// SillyTavern puts the text in its input box, which no server can do, so an
/// awaited impersonation sends it as the run's output instead. Its optional
/// prompt is refused for the reason `/continue`'s is.
fn impersonate<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        no_nudge(call)?;
        run(call, Kind::Impersonate).await
    })
}

/// `/stop`: stops the generation under way and answers whether there was one.
/// What arrived before it is kept, as it is when the reply route is asked to
/// stop.
fn stop(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let (card, chat) = site(call)?;
    let stopped = interrupt(call.run.state(), &card, &chat);
    Ok(Value::Text(stopped.to_string()))
}

/// Runs one generation: awaited when `await=true`, and otherwise started and
/// left to run, which is how SillyTavern reads the same argument.
async fn run(call: &mut Call<'_, '_>, kind: Kind) -> Result<Value, Error> {
    let asking = asking(call, kind)?;
    let state = call.run.state().clone();
    if !call.named.is_on("await") {
        tokio::spawn(async move {
            let _done = generate(&state, asking).await;
        });
        return Ok(Value::default());
    }
    let answered = call
        .run
        .sink()
        .pause(generate(&state, asking))
        .await
        .map_err(refused)?;
    let said = taken(call, answered)?;
    if kind == Kind::Impersonate && !said.is_empty() {
        let _gone = call.run.sink().say(said).await;
    }
    Ok(Value::default())
}

fn no_nudge(call: &Call<'_, '_>) -> Result<(), Error> {
    if call.text().trim().is_empty() {
        return Ok(());
    }
    Err(Error::refused(
        "a prompt to nudge this generation with is not read yet: the prompt builder carries an instruction for a quiet reply alone",
    ))
}
