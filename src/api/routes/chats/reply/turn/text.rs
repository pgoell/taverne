//! A turn for a text completion server, which the settings select with
//! `main_api` set to `textgenerationwebui`: the server, its model and key,
//! the samplers `textgenerationwebui_settings` holds, and the one-string
//! prompt, as `getTextGenServer`, `getTextGenModel` and
//! `getTextGenGenerationData` read them
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/textgen-settings.js>).

use serde_json::{Map, Value};

use crate::api::error::{Code, Error};
use crate::api::routes::chats::reply::Kind;
use crate::api::routes::chats::reply::turn::{COUNTER, Outgoing, Turn};
use crate::api::state::Shared;
use crate::prompt::build::chat_completion::message::Message;
use crate::prompt::build::context::Kind as Generation;
use crate::prompt::build::text_completion::build::{Inputs, build};
use crate::prompt::build::text_completion::options::Options;
use crate::prompt::build::text_completion::reply::clean;
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::provider::backend::{Backend, Events, Request, Sampling};
use crate::provider::chat::connect::Client;
use crate::provider::error::ProviderError;
use crate::provider::http;
use crate::provider::key::Key;
use crate::provider::text::client::{Client as TextClient, Completion, Endpoint};
use crate::provider::text::samplers::{Dry, DynamicTemperature, Mirostat, Samplers, Xtc};
use crate::store::presets::text_completion::TextCompletion;
use crate::store::settings::file::Settings;
use crate::store::settings::profiles::profile::Mode;
use crate::store::settings::profiles::target::{Target, text_model_key};
use crate::store::settings::secrets::Service;

const SETTINGS: &str = "textgenerationwebui_settings";

/// The text completion server the settings select, and the options its
/// prompt is built with.
pub(in crate::api::routes::chats::reply) struct Server {
    endpoint: Endpoint,
    base: String,
    key: Option<Key>,
    policy: http::Policy,
    /// The model to ask, empty for a server that serves the one it loaded.
    pub model: String,
    /// `extra.api` of a message it writes, SillyTavern's `getGeneratingApi`.
    pub api: String,
    pub options: Options,
    samplers: TextCompletion,
}

impl Server {
    /// The server the settings select, `None` while they select chat
    /// completion. `asked` is the model to ask over the one the settings
    /// name.
    pub fn selected(
        shared: &Shared,
        settings: &Settings,
        asked: Option<String>,
    ) -> Result<Option<Self>, Error> {
        if settings.at(&["main_api"]).and_then(Value::as_str) != Some(Target::main_api_of(Mode::Tc))
        {
            return Ok(None);
        }
        let kind = settings
            .at(&[SETTINGS, "type"])
            .and_then(Value::as_str)
            .unwrap_or("ooba");
        let endpoint = Endpoint::from_slug(kind).ok_or_else(|| {
            Error::new(
                Code::BadRequest,
                format!("taverne cannot ask a {kind} text completion server yet"),
            )
        })?;
        let base = if endpoint == Endpoint::OpenRouter {
            shared.models().to_owned()
        } else {
            let url = text(settings, &[SETTINGS, "server_urls", kind]).ok_or_else(|| {
                Error::new(
                    Code::BadRequest,
                    format!("no server URL is set for the {kind} text completion server"),
                )
            })?;
            versioned(&url)
        };
        let model = asked
            .filter(|model| !model.is_empty())
            .or_else(|| text(settings, &[SETTINGS, &text_model_key(kind)]))
            .unwrap_or_default();
        if endpoint == Endpoint::OpenRouter && model.is_empty() {
            return Err(ProviderError::NoModel.into());
        }
        let key = match Service::from_slug(kind) {
            Some(service) => shared.key(service)?.map(|(key, _)| key),
            None => None,
        };
        Ok(Some(Self {
            endpoint,
            base,
            key,
            policy: shared.outbound_policy(),
            model,
            api: if kind == "ooba" {
                "textgenerationwebui".to_owned()
            } else {
                kind.to_owned()
            },
            options: Options::read(settings)
                .map_err(|failed| Error::new(Code::BadRequest, failed.to_string()))?,
            samplers: TextCompletion::from_fields(
                settings
                    .at(&[SETTINGS])
                    .and_then(Value::as_object)
                    .unwrap_or(&Map::new()),
            ),
        }))
    }
}

/// A text completion turn's prompt and request, and what cleans its reply.
pub(in crate::api::routes::chats::reply) struct Text {
    pub server: Server,
    pub completion: Completion,
    kind: Kind,
    instruction: String,
    group: Option<Vec<String>>,
    /// The text of the message a continuing turn adds to.
    continued: Option<String>,
}

impl Text {
    /// Builds the prompt for `inputs` and the request that carries it.
    /// `count` counts a text's tokens.
    pub fn build(
        server: Server,
        inputs: &Inputs<'_>,
        context: &Context,
        variables: &mut Variables,
        count: &dyn Fn(&str) -> usize,
        continued: Option<String>,
    ) -> Result<Self, Error> {
        let prompt = build(inputs, &server.options, context, variables, count)
            .map_err(|failed| Error::new(Code::BadRequest, failed.to_string()))?;
        let mut completion = Completion::new(server.model.clone(), prompt.text);
        completion.samplers = samplers(&server.samplers, server.options.reply_length, prompt.stops);
        let (kind, instruction) = match inputs.kind {
            Generation::Quiet(instruction) => (Kind::Quiet, instruction.to_owned()),
            Generation::Continue => (Kind::Continue, String::new()),
            Generation::Impersonate => (Kind::Impersonate, String::new()),
            Generation::Normal => (Kind::Send, String::new()),
        };
        Ok(Self {
            server,
            completion,
            kind,
            instruction,
            group: inputs.group.map(<[String]>::to_vec),
            continued,
        })
    }

    /// Asks the server for the completion.
    pub async fn ask(&self) -> Result<Events, ProviderError> {
        let server = &self.server;
        let client = TextClient::new(server.endpoint, server.base.clone(), server.key.clone())
            .with_policy(server.policy);
        Ok(client.reply(&self.completion).await?.events)
    }

    /// `reply` as `cleanUpMessage` leaves it. A continuing turn's reply is
    /// cleaned with the message it goes on from, and loses that start again.
    pub fn clean(&self, reply: &str, context: &Context, variables: &mut Variables) -> String {
        let kind = self.kind.generation(&self.instruction);
        let stops = &self.completion.samplers.common.stop;
        let options = &self.server.options;
        let group = self.group.as_deref();
        if let Some(before) = &self.continued {
            let whole = clean(
                &format!("{before}{reply}"),
                options,
                context,
                variables,
                kind,
                stops,
                group,
            );
            if let Some(added) = whole.strip_prefix(before.as_str()) {
                return added.to_owned();
            }
        }
        clean(reply, options, context, variables, kind, stops, group)
    }
}

/// `server_urls[type]`, the setting's text when it holds any.
fn text(settings: &Settings, path: &[&str]) -> Option<String> {
    settings
        .at(path)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|found| !found.is_empty())
        .map(str::to_owned)
}

/// The API root of a server SillyTavern names by its address, which its
/// server reaches under `/v1` whether the address ends in it or not
/// (`trimV1` in `src/util.js`).
fn versioned(url: &str) -> String {
    let url = url.trim_end_matches('/');
    let url = url.strip_suffix("/v1").unwrap_or(url);
    format!("{url}/v1")
}

/// The samplers of `settings` that change the reply, each left out where it
/// holds the value that turns it off.
fn samplers(settings: &TextCompletion, reply_length: usize, stop: Vec<String>) -> Samplers {
    let on = |value: f64, off: f64| (value != off).then_some(value);
    let whole = |value: f64| {
        let rounded = value.round();
        (rounded >= 1.0 && rounded <= f64::from(u32::MAX)).then_some(rounded as u32)
    };
    let breakers = serde_json::from_str(&settings.dry_sequence_breakers).unwrap_or_default();
    Samplers {
        common: Sampling {
            temperature: Some(settings.temp),
            top_p: Some(settings.top_p),
            top_k: whole(settings.top_k),
            min_p: on(settings.min_p, 0.0),
            top_a: on(settings.top_a, 0.0),
            repetition_penalty: on(settings.rep_pen, 1.0),
            frequency_penalty: on(settings.freq_pen, 0.0),
            presence_penalty: on(settings.presence_pen, 0.0),
            max_tokens: u32::try_from(reply_length).ok(),
            seed: None,
            stop,
        },
        typical_p: on(settings.typical_p, 1.0),
        tfs: on(settings.tfs, 1.0),
        repetition_penalty_range: whole(settings.rep_pen_range),
        smoothing_factor: on(settings.smoothing_factor, 0.0),
        mirostat: whole(settings.mirostat_mode).map(|version| Mirostat {
            version,
            tau: settings.mirostat_tau,
            eta: settings.mirostat_eta,
        }),
        dynamic_temperature: settings.dynatemp.then(|| DynamicTemperature {
            range: (settings.max_temp - settings.min_temp) / 2.0,
            exponent: settings.dynatemp_exponent,
        }),
        dry: on(settings.dry_multiplier, 0.0).map(|multiplier| Dry {
            multiplier,
            base: settings.dry_base,
            allowed_length: whole(settings.dry_allowed_length).unwrap_or(2),
            sequence_breakers: breakers,
        }),
        xtc: on(settings.xtc_probability, 0.0).map(|probability| Xtc {
            threshold: settings.xtc_threshold,
            probability,
        }),
        ignore_eos: settings.ignore_eos_token || settings.ban_eos_token,
    }
}

/// What a turn is asked through, once the settings name everything it needs.
enum Through<'a> {
    Text(&'a Text),
    Connected(Client, &'a Request),
}

impl Turn {
    pub fn model(&self) -> &str {
        match &self.outgoing {
            Outgoing::Chat(chat) => &chat.request.model,
            Outgoing::Text(text) => &text.completion.model,
        }
    }

    pub fn prompt(&self) -> &[Message] {
        match &self.outgoing {
            Outgoing::Chat(chat) => &chat.prompt,
            Outgoing::Text(_) => &[],
        }
    }

    /// Whether anything names the model to ask, which a text completion turn
    /// takes from the server it is sent to instead. A dry run needs this much
    /// and no connection, since it sends nothing.
    pub fn names_a_model(&self) -> bool {
        matches!(self.outgoing, Outgoing::Text(_)) || !self.model().is_empty()
    }

    /// How the turn would be asked: the text completion server it names, or
    /// the provider the connection settings name, with the key in use for it.
    fn through(&self, shared: &Shared) -> Result<Through<'_>, Error> {
        match &self.outgoing {
            Outgoing::Text(text) => Ok(Through::Text(text)),
            Outgoing::Chat(_) if !self.names_a_model() => Err(ProviderError::NoModel.into()),
            Outgoing::Chat(chat) => Ok(Through::Connected(
                shared.connect(&shared.settings()?)?.client,
                &chat.request,
            )),
        }
    }

    /// Why the turn cannot be asked at all, which is what can be known of the
    /// provider before anything is sent or written. A reply saves the user's
    /// message and reports it through its stream, as it reports the
    /// provider's own failures; a caller that keeps nothing, such as the dry
    /// run, answers it as the request's failure. The before-generation quick
    /// replies run only for a turn that has none.
    pub fn unasked(&self, shared: &Shared) -> Option<Error> {
        self.through(shared).err()
    }

    /// Asks the text completion server, or the provider the connection
    /// names, for the reply.
    pub async fn ask(&self, shared: &Shared) -> Result<Events, Error> {
        match self.through(shared)? {
            Through::Text(text) => Ok(text.ask().await?),
            Through::Connected(client, request) => Ok(client.reply(request).await?),
        }
    }

    /// A text completion turn's prompt and the strings it stops at.
    pub fn text_prompt(&self) -> (Option<String>, Vec<String>) {
        match &self.outgoing {
            Outgoing::Chat(_) => (None, Vec::new()),
            Outgoing::Text(text) => (
                Some(text.completion.prompt.clone()),
                text.completion.samplers.common.stop.clone(),
            ),
        }
    }

    /// What the prompt costs, in the model's tokens.
    pub fn tokens(&self) -> usize {
        match &self.outgoing {
            Outgoing::Text(text) => COUNTER.count(self.model(), &text.completion.prompt),
            Outgoing::Chat(chat) => chat.prompt.iter().map(|message| message.tokens).sum(),
        }
    }

    /// `extra.api` of a message the turn writes, as SillyTavern's
    /// `getGeneratingApi` names it: the text completion server's kind, or the
    /// chat completion source replies come from.
    pub fn api(&self) -> &str {
        match &self.outgoing {
            Outgoing::Chat(chat) => &chat.source,
            Outgoing::Text(text) => &text.server.api,
        }
    }
}
