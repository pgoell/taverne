use super::{Command, given, refused, settings, template};
use crate::extensions::script::commands::chat::{change, folder};
use crate::extensions::script::commands::{Act, Arg, Call, Kind as ArgKind};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::{Value, number};
use crate::format::chat::Chat;
use crate::prompt::build::reasoning::split::{Piece, Split};
use crate::prompt::build::reasoning::stored::{Kind, Reasoning};
use crate::prompt::build::reasoning::template::Settings as Reasoned;
use crate::prompt::macros::engine::evaluate;
use crate::store::chats::ChatError;
use crate::store::data_dir::Kind as Templates;

/// Reasoning: a message's block, the template that marks one, and splitting
/// or joining a block and a text by it.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["reasoning-get", "get-reasoning"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(get),
    },
    Command {
        names: &["reasoning-set", "set-reasoning"],
        shape: Shape::WHOLE,
        named: &[Arg::text("at").of(ArgKind::Number)],
        act: Act::Now(set),
    },
    Command {
        names: &["reasoning-parse", "parse-reasoning"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("strict").of(ArgKind::Bool),
            Arg::text("return").among(&["reasoning", "content"]),
        ],
        act: Act::Now(parse),
    },
    Command {
        names: &["reasoning-format", "format-reasoning"],
        shape: Shape::WHOLE,
        named: &[Arg::text("reasoning")],
        act: Act::Now(format),
    },
    Command {
        names: &[
            "reasoning-template",
            "reasoning-formatting",
            "reasoning-preset",
        ],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(selected),
    },
];

/// `/reasoning-get 3` answers the reasoning message 3 keeps, and
/// `/reasoning-get` that of the newest message.
fn get(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let held = chat(call)?;
    let Some(at) = place(given(call).as_deref(), &held) else {
        return Ok(Value::default());
    };
    let found = held
        .message(at)
        .and_then(|message| Reasoning::of(&message))
        .map(|reasoning| reasoning.text)
        .unwrap_or_default();
    Ok(Value::Text(found))
}

/// `/reasoning-set at=3 Thinking…` writes that reasoning into message 3, or
/// into the newest message without `at=`, and answers what it wrote. The
/// block is marked as written by hand, as SillyTavern marks one.
fn set(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let text = call.text();
    let wanted = call.named.text("at");
    let reasoning = Reasoning {
        text: text.clone(),
        duration: None,
        kind: Some(Kind::Manual),
    };
    let mut written = None;
    change(call.run, |chat| {
        written = place(wanted.as_deref(), chat);
        match written {
            Some(at) if chat.set_extra(at, reasoning.to_extra()) => Ok(()),
            Some(at) => Err(ChatError::NoMessage(at)),
            None => Ok(()),
        }
    })?;
    if written.is_none() {
        return Ok(Value::default());
    }
    Ok(Value::Text(text))
}

/// `/reasoning-parse <text>` splits a reasoning block out of the text by the
/// template's markers. `return=content` answers the text without the block
/// instead of the block itself, and `strict=off` lets the block start
/// anywhere.
///
/// taverne's splitter only reads a block that opens the text, so `strict=off`
/// is turned down rather than quietly read as `on`.
fn parse(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let text = call.text();
    if call.named.is_off("strict") {
        return Err(Error::refused(
            "strict=off is not supported: taverne reads a reasoning block only at the start of a text",
        ));
    }
    let wants_content = call.named.text("return").as_deref() == Some("content");
    let held = reasoned(call)?;
    let Some(mut split) = Split::new(&held.template) else {
        return Ok(Value::Text(if wants_content {
            text
        } else {
            String::new()
        }));
    };
    let mut pieces = split.push(&text);
    pieces.extend(split.finish());
    let mut reasoning = String::new();
    let mut content = String::new();
    for piece in pieces {
        match piece {
            Piece::Reasoning(part) => reasoning.push_str(&part),
            Piece::Text(part) => content.push_str(&part),
        }
    }
    if reasoning.is_empty() {
        return Ok(Value::Text(if wants_content {
            text
        } else {
            String::new()
        }));
    }
    Ok(Value::Text(if wants_content { content } else { reasoning }))
}

/// `/reasoning-format reasoning=… <text>` joins the two the way the template
/// frames them: prefix, reasoning, suffix, separator, then the text. It
/// answers nothing when the template marks nothing or there is no reasoning,
/// as SillyTavern's does.
fn format(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let content = call.text();
    let reasoning = call.named.text("reasoning").unwrap_or_default();
    let held = reasoned(call)?;
    let marks = &held.template;
    if reasoning.is_empty() || marks.prefix.is_empty() || marks.suffix.is_empty() {
        return Ok(Value::default());
    }
    let context = call.run.context().clone();
    let variables = call.run.variables();
    let prefix = evaluate(&marks.prefix, &context, variables);
    let suffix = evaluate(&marks.suffix, &context, variables);
    let separator = evaluate(&marks.separator, &context, variables);
    let framed = format!("{prefix}{reasoning}{suffix}{separator}{content}");
    Ok(Value::Text(framed))
}

/// `/reasoning-template DeepSeek` selects a reasoning template by name, and
/// with nothing answers the one in force.
fn selected(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    template(call, Templates::Reasoning, "reasoning", false)
}

/// The reasoning settings as the prompt builder reads them.
fn reasoned(call: &Call<'_, '_>) -> Result<Reasoned, Error> {
    Ok(Reasoned::read(&settings(call)?))
}

/// Which message a reasoning command works on: the one `wanted` numbers, or
/// the newest. A number no message carries answers `None`, as SillyTavern's
/// commands answer nothing for one.
fn place(wanted: Option<&str>, chat: &Chat) -> Option<usize> {
    let last = chat.len().checked_sub(1);
    let Some(wanted) = wanted.filter(|text| !text.trim().is_empty()) else {
        return last;
    };
    let at = number(wanted).filter(|at| *at >= 0.0)?;
    let at = at as usize;
    (at < chat.len()).then_some(at)
}

/// The chat the run belongs to, read afresh.
fn chat(call: &Call<'_, '_>) -> Result<Chat, Error> {
    call.run
        .state()
        .chats()
        .read(folder(call.run), &call.run.site().chat)
        .map_err(refused)
}
