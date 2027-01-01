//! The generations with no chat behind them: `/genraw`, which answers the
//! prompt alone, and `/profile-genstream`, which answers it through a
//! connection profile and sends the answer out as it arrives.

use tokio::sync::mpsc;

use super::{LENGTH, STOP, TRIM, length, refused, stops};
use crate::api::routes::chats::reply::{Bare, bare};
use crate::extensions::script::commands::{Act, Answer, Arg, Call, Command, Kind};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::prompt::build::reasoning::template::Settings as Thinking;
use crate::store::settings::profiles::profile::Profiles;

/// The default `length=` of `/profile-genstream`, which its own argument
/// names.
const TOKENS: u32 = 2048;

/// How many pieces of the answer are held while the run passes them on.
const DELTAS: usize = 64;

/// The generations that carry their whole prompt themselves.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["genraw"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("system"),
            Arg::text("prefill"),
            LENGTH,
            STOP,
            TRIM,
        ],
        act: Act::Later(genraw),
    },
    Command {
        names: &["profile-genstream"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("system"),
            Arg::text("profile"),
            LENGTH,
            STOP,
            Arg::text("reasoning").of(Kind::Bool),
            Arg::text("onComplete").of(Kind::Closure),
        ],
        act: Act::Later(genstream),
    },
];

/// `/genraw prompt`: answers the prompt with no chat history and no character
/// card behind it, and hands the answer down the pipe.
fn genraw<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let prompt = call.text();
        if prompt.trim().is_empty() {
            return Ok(Value::default());
        }
        let asked = Bare {
            prompt,
            system: call.named.text("system").unwrap_or_default(),
            prefill: call.named.text("prefill").unwrap_or_default(),
            model: None,
            length: length(call),
            stop: stops(call),
        };
        let state = call.run.state().clone();
        let bared = call
            .run
            .sink()
            .pause(bare(&state, asked, None))
            .await
            .map_err(refused)?;
        Ok(Value::Text(unnamed(call, bared.text)))
    })
}

/// `/profile-genstream prompt`: the same, through the model a connection
/// profile names, with each piece of the answer sent out as it arrives.
///
/// SillyTavern shows those pieces in a panel of its own with a stop button
/// and a label, so `generating`, `completed`, `delay`, `stop` and `onStop`
/// belong to that panel and have nothing to do here. `onComplete` runs once
/// the answer is whole.
fn genstream<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let prompt = call.text();
        if prompt.trim().is_empty() {
            return Ok(Value::default());
        }
        let asked = Bare {
            prompt,
            system: call.named.text("system").unwrap_or_default(),
            prefill: String::new(),
            model: profiled(call)?,
            length: Some(length(call).unwrap_or(TOKENS)),
            stop: stops(call),
        };
        let bared = streamed(call, asked).await?;
        let said = if call.named.is_on("reasoning") {
            thought(call, &bared.0, &bared.1)
        } else {
            bared.1
        };
        if let Some(closure) = call.named.get("onComplete").cloned()
            && closure.as_closure().is_some()
        {
            let _finished = call.enter(&closure, Vec::new(), Vec::new()).await?;
        }
        Ok(Value::Text(said))
    })
}

/// Asks for `asked` and sends each piece of its text out as it arrives,
/// answering the reasoning and the text once it is whole.
async fn streamed(call: &Call<'_, '_>, asked: Bare) -> Result<(String, String), Error> {
    let state = call.run.state().clone();
    let (out, mut deltas) = mpsc::channel(DELTAS);
    let generating = bare(&state, asked, Some(out));
    let saying = async {
        while let Some(delta) = deltas.recv().await {
            if !delta.reasoning {
                let _gone = call.run.sink().say(delta.text).await;
            }
        }
    };
    let (bared, ()) = call
        .run
        .sink()
        .pause(async { tokio::join!(generating, saying) })
        .await;
    let bared = bared.map_err(refused)?;
    Ok((bared.reasoning, bared.text))
}

/// The model a connection profile names: the one `profile=` picks by id or by
/// name, else the one the settings have selected.
fn profiled(call: &Call<'_, '_>) -> Result<Option<String>, Error> {
    let settings = call.run.state().settings().map_err(refused)?;
    let given = call
        .named
        .text("profile")
        .map(|given| given.trim().to_owned())
        .filter(|given| !given.is_empty());
    let found = match given {
        Some(given) => Profiles::list(&settings)
            .into_iter()
            .find(|profile| profile.id == given || profile.name == given)
            .ok_or_else(|| Error::refused(format!("no connection profile is named \"{given}\"")))?,
        None => {
            let selected = Profiles::selected(&settings).ok_or_else(|| {
                Error::refused("no connection profile is given with profile= or selected")
            })?;
            Profiles::get(&settings, &selected)
                .ok_or_else(|| Error::refused("the selected connection profile is gone"))?
        }
    };
    Ok(found.included().model)
}

/// `reasoning=true`: the answer with the model's own reasoning in front of
/// it, wrapped as the reasoning template wraps it, which is what
/// SillyTavern's `formatReasoning` builds.
fn thought(call: &Call<'_, '_>, reasoning: &str, text: &str) -> String {
    if reasoning.trim().is_empty() {
        return text.to_owned();
    }
    let Ok(settings) = call.run.state().settings() else {
        return text.to_owned();
    };
    let template = Thinking::read(&settings).template;
    format!(
        "{}{reasoning}{}{}{text}",
        template.prefix, template.suffix, template.separator
    )
}

/// `trim=`: the answer without the `{{user}}:` or `{{char}}:` the model may
/// have opened it with, which SillyTavern's `cleanUpMessage` takes off unless
/// `trim=off` keeps it.
fn unnamed(call: &Call<'_, '_>, text: String) -> String {
    if call.named.is_off("trim") {
        return text;
    }
    let context = call.run.context();
    let mut out = text.trim_start().to_owned();
    for name in [context.char.clone(), context.user.clone()] {
        if name.is_empty() {
            continue;
        }
        if let Some(rest) = out.strip_prefix(&format!("{name}:")) {
            out = rest.trim_start().to_owned();
        }
    }
    out
}
