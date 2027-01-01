//! STscript commands backed by built-in extensions: `/summarize`, `/translate`,
//! `/caption`, `/expression-classify`, `/expression-list`, and
//! `/expression-fallback`.

use serde_json::{Map, Value as Json};

use super::{refused, site};
use crate::api::routes::chats::reply::{Asking, Kind, generate, summarize_card};
use crate::api::routes::provider::extensions::caption::caption_url;
use crate::api::routes::provider::extensions::expressions::classify_chat;
use crate::api::routes::provider::extensions::translate::translate_text;
use crate::extensions::expressions::{self, Settings as ExpressionSettings};
use crate::extensions::script::commands::{Act, Answer, Arg, Call, Command, Kind as ArgKind};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::store::characters::sprites::Sprites;
use crate::store::chats::Chats;
use crate::store::settings::file::Settings as File;

/// Extension-backed STscript commands registered under the generation group.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["summarize"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(summarize),
    },
    Command {
        names: &["translate"],
        shape: Shape::WHOLE,
        named: &[Arg::text("target")],
        act: Act::Later(translate),
    },
    Command {
        names: &["caption"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("prompt"),
            Arg::text("url"),
            Arg::text("mesId").of(ArgKind::Number),
        ],
        act: Act::Later(caption),
    },
    Command {
        names: &["expression-classify", "classify"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(classify),
    },
    Command {
        names: &["expression-list", "expressions"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Later(list_expressions),
    },
    Command {
        names: &["expression-fallback"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(fallback_expression),
    },
];

fn summarize<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let (card, chat) = site(call)?;
        let state = call.run.state().clone();
        let given = call.text();
        if given.trim().is_empty() {
            let text = call
                .run
                .sink()
                .pause(summarize_card(&state, &card, &chat))
                .await
                .map_err(refused)?;
            return Ok(Value::Text(text));
        }
        let mut asking = Asking::new(&card, &chat, Kind::Quiet);
        asking.instruction = format!(
            "Summarize the following text concisely:\n\n{}",
            given.trim()
        );
        asking.aside = true;
        let answered = call
            .run
            .sink()
            .pause(generate(&state, asking))
            .await
            .map_err(refused)?;
        if let Some(failed) = answered.error {
            return Err(refused(failed));
        }
        Ok(Value::Text(answered.text))
    })
}

fn translate<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let text = call.text();
        if text.trim().is_empty() {
            return Ok(Value::Text(String::new()));
        }
        let target = call.named.text("target");
        let state = call.run.state().clone();
        let out = call
            .run
            .sink()
            .pause(translate_text(&state, &text, target.as_deref(), None))
            .await
            .map_err(refused)?;
        Ok(Value::Text(out))
    })
}

fn resolve_caption_url(call: &Call<'_, '_>) -> Result<String, Error> {
    if let Some(url) = call.named.text("url").filter(|u| !u.trim().is_empty()) {
        return Ok(url.trim().to_owned());
    }
    let (card, chat_name) = site(call)?;
    let chat = Chats::new(call.run.state().data().clone())
        .read(card.as_str(), &chat_name)
        .map_err(|err| refused(err.into()))?;
    if let Some(raw_id) = call.named.text("mesId") {
        let index: usize = raw_id
            .trim()
            .parse()
            .map_err(|_| Error::refused("/caption mesId must be a message index"))?;
        let url = chat
            .message(index)
            .and_then(|msg| msg.extra()?.get("image"))
            .and_then(Json::as_str)
            .ok_or_else(|| Error::refused("/caption found no image on that message"))?;
        return Ok(url.to_owned());
    }
    for index in (0..chat.len()).rev() {
        if let Some(url) = chat
            .message(index)
            .and_then(|msg| msg.extra()?.get("image"))
            .and_then(Json::as_str)
        {
            return Ok(url.to_owned());
        }
    }
    Err(Error::refused(
        "/caption needs url= or a message with an attached image",
    ))
}

fn caption<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let url = resolve_caption_url(call)?;
        let unnamed = call.text();
        let prompt = (!unnamed.trim().is_empty())
            .then_some(unnamed)
            .or_else(|| call.named.text("prompt"));
        let card = call.run.site().card.clone();
        let state = call.run.state().clone();
        let captioned = call
            .run
            .sink()
            .pause(caption_url(
                &state,
                &url,
                prompt.as_deref(),
                card.as_deref(),
            ))
            .await
            .map_err(refused)?;
        Ok(Value::Text(captioned.caption))
    })
}

fn classify<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let (card, chat) = site(call)?;
        let given = call.text();
        let text = (!given.trim().is_empty()).then_some(given.as_str());
        let state = call.run.state().clone();
        let label = call
            .run
            .sink()
            .pause(classify_chat(&state, &card, &chat, None, text))
            .await
            .map_err(refused)?
            .unwrap_or_default();
        Ok(Value::Text(label))
    })
}

fn list_expressions<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let state = call.run.state().clone();
        let settings = ExpressionSettings::read(&state.settings().map_err(refused)?);
        let held = match call.run.site().card.as_deref() {
            Some(card) => Sprites::new(state.data().clone())
                .list(card)
                .unwrap_or_default()
                .into_iter()
                .map(|sprite| sprite.label)
                .collect(),
            None => Vec::new(),
        };
        let labels = settings.labels(&held);
        let encoded = serde_json::to_string(&labels).unwrap_or_else(|_| "[]".to_owned());
        Ok(Value::Text(encoded))
    })
}

fn fallback_expression<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let state = call.run.state().clone();
        let given = call.text().trim().to_owned();
        if !given.is_empty() {
            File::change::<_, crate::api::error::Error>(state.data(), |settings| {
                let mut patch = Map::new();
                patch.insert("fallback_expression".to_owned(), Json::from(given.clone()));
                settings.merge_at(&expressions::AT, patch);
                Ok(())
            })
            .map_err(refused)?;
            return Ok(Value::Text(given));
        }
        let settings = ExpressionSettings::read(&state.settings().map_err(refused)?);
        Ok(Value::Text(settings.fallback))
    })
}
