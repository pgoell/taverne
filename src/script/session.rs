//! One script run in a character's chat: the macro context the chat's own
//! prompt would be built from, the two variable stores the run writes into,
//! and both of them saved back when it ends.
//!
//! A script a user types and a tool's action the model calls both run here,
//! so the two see the same chat, the same macros and the same variables.

use std::sync::Arc;

use serde_json::{Map, Value as Json};

use super::commands::{Registry, registry};
use super::parse::Closure;
use super::run::effect::{Abort, Sink};
use super::run::error::Error as RunError;
use super::run::value::Value;
use super::run::{Runtime, Setting, Site};
use crate::api::error::Error;
use crate::api::state::Shared;
use crate::format::chat::{Chat, Header};
use crate::prompt::build::context::Inputs;
use crate::prompt::macros::context::variables::{Store, Variables};
use crate::prompt::macros::context::{Clock, Context};
use crate::store::characters::Characters;
use crate::store::chats::Folder;
use crate::store::settings::file::Settings;
use crate::store::settings::personas::{self, Persona};

/// A chat a script runs in, opened once and run in as often as the caller
/// likes. Nothing the runs write into the two variable stores reaches the
/// data folder until [`Self::keep`].
pub struct Session<'a> {
    state: &'a Shared,
    /// Which chat the runs belong to. A `/renamechat` or a `/rename-char`
    /// moves it, so this is where the variables are saved, not where they
    /// were read.
    site: Site,
    held: Chat,
    settings: Settings,
    context: Context,
    variables: Variables,
}

impl<'a> Session<'a> {
    /// Reads the chat, the settings and both variable stores, and works out
    /// the macro context from them.
    pub fn open(state: &'a Shared, card: &str, chat: &str) -> Result<Self, Error> {
        Self::in_chat(
            state,
            &Site {
                card: Some(card.to_owned()),
                chat: chat.to_owned(),
            },
        )
    }

    /// The same for a chat named by its [`Site`], which is how a group chat
    /// is opened: it lies in the group chats folder and has no card, so the
    /// macros a card fills read empty.
    pub fn in_chat(state: &'a Shared, site: &Site) -> Result<Self, Error> {
        let settings = state.settings()?;
        let held = state.chats().read(folder(site), &site.chat)?;
        let context = context(state, site, &held, &settings);
        let variables = Variables::new(
            held.header().and_then(Header::variables),
            settings.variables(),
        );
        Ok(Self {
            state,
            site: site.clone(),
            held,
            settings,
            context,
            variables,
        })
    }

    /// Reads `script` and runs it, answering what its last command left in
    /// the pipe.
    pub async fn script(
        &mut self,
        script: &str,
        sink: &Sink,
        abort: Abort,
    ) -> Result<Value, RunError> {
        self.scoped(script, Vec::new(), sink, abort).await
    }

    /// The same, with `macros` readable in the run's own scope, which is how
    /// a quick reply's arguments reach its script as `{{arg::name}}`.
    pub async fn scoped(
        &mut self,
        script: &str,
        macros: Vec<(String, Value)>,
        sink: &Sink,
        abort: Abort,
    ) -> Result<Value, RunError> {
        let registry = registry();
        let mut runtime = self.runtime(&registry, sink, abort);
        let ended = runtime.scoped(script, macros).await;
        let site = runtime.site().clone();
        drop(runtime);
        self.site = site;
        ended
    }

    /// Runs `closure` as its own run, with `provided` bound as variables of
    /// its scope, and answers what it left in the pipe.
    pub async fn closure(
        &mut self,
        closure: Arc<Closure>,
        provided: Vec<(String, Value)>,
        sink: &Sink,
        abort: Abort,
    ) -> Result<Value, RunError> {
        let registry = registry();
        let mut runtime = self.runtime(&registry, sink, abort);
        let finished = runtime.call(closure, None, provided, Vec::new()).await;
        let site = runtime.site().clone();
        drop(runtime);
        self.site = site;
        Ok(finished?.pipe)
    }

    fn runtime<'r>(
        &'r mut self,
        registry: &'r Registry,
        sink: &'r Sink,
        abort: Abort,
    ) -> Runtime<'r> {
        Runtime::new(Setting {
            registry,
            variables: &mut self.variables,
            context: &self.context,
            state: self.state,
            sink,
            abort,
            site: self.site.clone(),
            flags: self.settings.parser_flags(),
        })
    }

    /// What the runs set or deleted in the chat's own variables, applied to
    /// `chat_metadata.variables` as the file holds it now; and likewise for
    /// the shared ones in `settings.json`. A variable someone else wrote
    /// while a run went on keeps its value.
    ///
    /// The chat written to is the one [`Self::site`] names, which a rename
    /// in a run may have moved.
    pub fn keep(&self) -> Result<(), Error> {
        let before = self
            .held
            .header()
            .and_then(Header::variables)
            .cloned()
            .unwrap_or_default();
        if &before != self.variables.chat() {
            self.state.chats().update_metadata(
                folder(&self.site),
                &self.site.chat,
                "variables",
                |now| {
                    let now = now.and_then(Json::as_object).cloned().unwrap_or_default();
                    Some(Json::Object(self.variables.applied(
                        Store::Chat,
                        &before,
                        now,
                    )))
                },
            )?;
        }
        let shared: Map<String, Json> = self.settings.variables().cloned().unwrap_or_default();
        if &shared != self.variables.global() {
            Settings::change(self.state.data(), |settings| {
                let now = settings.variables().cloned().unwrap_or_default();
                settings.set_variables(&self.variables.applied(Store::Global, &shared, now));
                Ok::<(), Error>(())
            })?;
        }
        Ok(())
    }
}

/// The macro context the run's arguments resolve against: the same values a
/// prompt for this chat would be built from.
fn context(state: &Shared, site: &Site, held: &Chat, settings: &Settings) -> Context {
    let header = Json::Object(
        held.header()
            .map(Header::fields)
            .cloned()
            .unwrap_or_default(),
    );
    let persona = personas::for_chat(settings, &header);
    let found = site
        .card
        .as_deref()
        .and_then(|card| Characters::new(state.data().clone()).read(card).ok())
        .map(|found| found.card);
    let inputs = Inputs {
        card: found.as_ref(),
        persona: persona.as_ref(),
        chat: Some(held),
        chat_id: &site.chat,
        clock: clock(),
        random_seed: seed(),
        model: "",
        input: "",
    };
    Context {
        rules: settings.macro_rules(),
        user: user_name(settings, persona.as_ref()),
        ..inputs.context()
    }
}

/// The folder the chat lies in: a card's chats, or the one every group chat
/// shares.
fn folder(site: &Site) -> Folder<'_> {
    match site.card.as_deref() {
        Some(card) => Folder::Card(card),
        None => Folder::Group,
    }
}

/// The name the user writes under: the chat's persona's, else the settings'
/// `username`, else SillyTavern's own default.
fn user_name(settings: &Settings, persona: Option<&Persona>) -> String {
    persona
        .map(|persona| persona.name.clone())
        .or_else(|| {
            settings
                .at(&["username"])
                .and_then(Json::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "User".to_owned())
}

/// A fresh seed for each run, so every `{{random}}` and every `{{roll}}` in
/// the script's arguments draws afresh.
fn seed() -> u64 {
    let mut bytes = [0u8; 8];
    getrandom::getrandom(&mut bytes).expect("the system has a random source");
    u64::from_le_bytes(bytes)
}

/// This moment, in the zone the server runs in, which the time macros read.
fn clock() -> Clock {
    let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
    Clock {
        now: now.timestamp().as_millisecond(),
        offset: now.offset().seconds() / 60,
    }
}
