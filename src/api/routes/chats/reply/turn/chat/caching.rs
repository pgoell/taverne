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

use crate::api::routes::chats::reply::turn::Turn;
use crate::provider::backend::{Caching, Lifetime};
use crate::store::settings::file::Settings;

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

impl Turn {
    /// The deepest breakpoint the request carries, as an index into
    /// [`Turn::prompt`]: the newest built message the cached prefix holds,
    /// which post-processing may have merged into fewer messages.
    pub fn deepest_breakpoint(&self) -> Option<usize> {
        let deepest = *crate::provider::chat::openrouter::cache::breakpoints(
            &self.request.messages,
            &self.request.caching,
        )
        .last()?;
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
