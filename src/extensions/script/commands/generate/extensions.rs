//! STscript commands backed by built-in extensions: `/summarize`, `/translate`,
//! `/caption`, and the `/expression-*` suite.

use serde_json::{Map, Value as Json};

use super::{refused, site};
use crate::api::routes::chats::reply::summarize_card;
use crate::api::routes::provider::extensions::caption::caption_url;
use crate::api::routes::provider::extensions::expressions::classify_chat;
use crate::api::routes::provider::extensions::translate::translate_text;
use crate::extensions::expressions::{self, Settings as ExpressionSettings};
use crate::extensions::script::commands::{Act, Answer, Arg, Call, Command};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::prompt::macros::context::variables::Store;
use crate::store::characters::sprites::Sprites;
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
        named: &[Arg::text("prompt")],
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
        named: &[Arg::text("return")],
        act: Act::Later(list_expressions),
    },
    Command {
        names: &["expression-fallback"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(fallback_expression),
    },
    Command {
        names: &["expression-folder-override", "spriteoverride", "costume"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(folder_override),
    },
    Command {
        names: &["expression-last", "lastsprite"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Later(last_expression),
    },
];

fn summarize<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let (card, chat) = site(call)?;
        let state = call.run.state().clone();
        let text = summarize_card(&state, &card, &chat)
            .await
            .map_err(refused)?;
        Ok(Value::Text(text))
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
        let out = translate_text(&state, &text, target.as_deref(), None)
            .await
            .map_err(refused)?;
        Ok(Value::Text(out))
    })
}

fn caption<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let url = call.text();
        if url.trim().is_empty() {
            return Err(Error::refused("/caption needs an uploaded image URL"));
        }
        let prompt = call.named.text("prompt");
        let card = call.run.site().card.clone();
        let state = call.run.state().clone();
        let captioned = caption_url(&state, url.trim(), prompt.as_deref(), card.as_deref())
            .await
            .map_err(refused)?;
        Ok(Value::Text(captioned.caption))
    })
}

fn classify<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let (card, chat) = site(call)?;
        let state = call.run.state().clone();
        let label = classify_chat(&state, &card, &chat, None)
            .await
            .map_err(refused)?
            .unwrap_or_default();
        if !label.is_empty() {
            call.run
                .variables()
                .write(Store::Chat, "last_expression", Json::from(label.clone()));
        }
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

fn folder_override<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let (card, _) = site(call)?;
        let state = call.run.state().clone();
        let given = call.text().trim().to_owned();
        let path = [
            "extension_settings",
            "expressions",
            "overrides",
            card.as_str(),
        ];
        if !given.is_empty() {
            File::change::<_, crate::api::error::Error>(state.data(), |settings| {
                settings.set(&path, Json::from(given.clone()));
                Ok(())
            })
            .map_err(refused)?;
            return Ok(Value::Text(given));
        }
        let current = state
            .settings()
            .map_err(refused)?
            .at(&path)
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_owned();
        Ok(Value::Text(current))
    })
}

fn last_expression<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let text = call.run.variables().read(Store::Chat, "last_expression");
        Ok(Value::Text(text))
    })
}
