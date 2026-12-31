//! Where a turn marks its prompt for a provider that caches only what it is
//! told to, read from `extension_settings.taverne.caching` in `settings.json`.
//! The keys are those of the `claude` block of SillyTavern's
//! `default/config.yaml`, which taverne has no file for:
//!
//! ```json
//! {"cachingAtDepth": 2, "enableSystemPromptCache": true, "extendedTTL": false}
//! ```
//!
//! A missing key keeps its default, and a negative `cachingAtDepth` puts no
//! breakpoint in the history, as SillyTavern's `-1` does.

use serde_json::Value;

use super::Chat;
use crate::api::routes::chats::reply::turn::cast::Home;
use crate::api::state::Shared;
use crate::prompt::build::chat_completion::settings::Settings as Builder;
use crate::prompt::build::reasoning::template::Settings as Thinking;
use crate::prompt::macros::context::Clock;
use crate::provider::backend::{Caching, Lifetime};
use crate::store::presets::chat_completion::Preset;
use crate::store::settings::file::Settings;
use crate::store::settings::personas::{Persona, Position};

pub(crate) const PATH: [&str; 3] = ["extension_settings", "taverne", "caching"];

/// Two changes of role into the history moves with the turns, so that each
/// request reads the prefix the one before it wrote.
const AT_DEPTH: usize = 2;

/// Returns where the settings say to mark the prompt, the end of the system
/// prompts and two changes of role into the history, for five minutes, when
/// they say nothing.
pub(crate) fn read(settings: &Settings) -> Caching {
    let block = settings.at(&PATH);
    let key = |name: &str| block.and_then(|block| block.get(name));
    Caching {
        at_depth: match key("cachingAtDepth").and_then(Value::as_i64) {
            None => Some(AT_DEPTH),
            Some(depth) => usize::try_from(depth).ok(),
        },
        system_prompt: key("enableSystemPromptCache")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        lifetime: if key("extendedTTL").and_then(Value::as_bool) == Some(true) {
            Lifetime::OneHour
        } else {
            Lifetime::FiveMinutes
        },
    }
}

/// Whether to keep the cached prompt prefix stable across turns by deferring
/// dynamic lorebook entries, clamping moving injections to depth 0, pinning
/// pre-history macro clock and randomness for the cache TTL, prioritizing
/// static lore under token budgets, pinning examples ahead of history, and
/// keeping reasoning and prompt regex depth windows out of the cached prefix.
pub(crate) fn stabilize_prefix(settings: &Settings) -> bool {
    settings
        .at(&PATH)
        .and_then(|block| block.get("stabilizePrefix"))
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

/// Whether prefix stabilization applies: `stabilizePrefix` is on and at least
/// one cache breakpoint (system prompt or history) is enabled.
pub(crate) fn stabilizes(settings: &Settings) -> bool {
    let caching = read(settings);
    (caching.system_prompt || caching.at_depth.is_some()) && stabilize_prefix(settings)
}

/// The caching stabilization policy for one turn, consolidating every rule
/// that keeps the cached prefix stable across turns.
pub(in crate::api::routes::chats::reply) struct Policy {
    pub stabilize: bool,
    pub cache_depth: Option<usize>,
    pub prefix_seed: Option<(Clock, u64)>,
}

impl Policy {
    pub fn for_turn(
        shared: &Shared,
        settings: &Settings,
        home: &Home,
        chat_id: &str,
        avatar: &str,
        clock: Clock,
        random_seed: u64,
    ) -> Self {
        let caching = read(settings);
        let stabilize = stabilizes(settings);
        let slot = match home {
            Home::Card(card) => crate::api::routes::chats::reply::key_of(card, chat_id),
            Home::Group => format!(
                "{}/{}",
                crate::api::routes::chats::reply::group::key_of(chat_id),
                avatar
            ),
        };
        let prefix_seed = stabilize.then(|| {
            shared
                .replies()
                .prefix_seed(&slot)
                .unwrap_or((clock, random_seed))
        });
        Self {
            stabilize,
            cache_depth: stabilize.then_some(caching.at_depth).flatten(),
            prefix_seed,
        }
    }

    /// Caps reasoning history additions to the uncached tail so earlier
    /// assistant messages never lose their reasoning inside the cached prefix.
    pub fn cap_reasoning(&self, thinking: &mut Thinking) {
        if thinking.add_to_prompts
            && let Some(depth) = self.cache_depth
        {
            thinking.max_additions = thinking.max_additions.min(depth / 2);
        }
    }

    pub fn apply_builder(&self, builder: &mut Builder) {
        builder.stabilize_prefix = self.stabilize;
        builder.prefix_seed = self.prefix_seed;
    }

    /// Promotes a moving in-chat persona description (`AtDepth`, `depth > 0`)
    /// into the static `personaDescription` system prompt marker when the
    /// preset keeps that marker enabled, so it stays cached and never trails
    /// behind the user's latest message.
    pub fn stabilize_persona(&self, persona: &mut Option<Persona>, preset: &Preset) {
        if !self.stabilize {
            return;
        }
        let Some(persona) = persona.as_mut() else {
            return;
        };
        if persona.position == Position::AtDepth
            && persona.depth > 0
            && preset
                .order()
                .iter()
                .find(|entry| entry.identifier == "personaDescription")
                .is_none_or(|entry| entry.enabled)
        {
            persona.position = Position::InPrompt;
        }
    }

    pub fn prompt_chat<'a>(
        &self,
        scripts: &crate::prompt::regex::scripts::Scripts,
        chat: &'a crate::format::chat::Chat,
        continuing: bool,
        context: &crate::prompt::macros::context::Context,
        variables: &mut crate::prompt::macros::context::variables::Variables,
    ) -> std::borrow::Cow<'a, crate::format::chat::Chat> {
        match self.cache_depth {
            Some(depth) => {
                scripts.prompt_chat_stabilized(chat, continuing, context, variables, depth)
            }
            None => scripts.prompt_chat(chat, continuing, context, variables),
        }
    }
}

impl Chat {
    /// The deepest breakpoint the request carries, as an index into
    /// [`Chat::prompt`]: the newest built message the cached prefix holds,
    /// which post-processing or Claude wire conversion may have merged into
    /// fewer messages.
    pub fn deepest_breakpoint(&self) -> Option<usize> {
        let marks = if self.source == "claude" {
            crate::provider::chat::claude::wire::breakpoints(
                &self.request.messages,
                &self.request.caching,
            )
        } else {
            crate::provider::chat::openrouter::cache::breakpoints(
                &self.request.messages,
                &self.request.caching,
            )
        };
        let deepest = *marks.last()?;
        match &self.origins {
            Some(origins) => origins
                .get(..=deepest)?
                .iter()
                .rev()
                .flatten()
                .next()
                .copied(),
            None => Some(deepest),
        }
    }
}
