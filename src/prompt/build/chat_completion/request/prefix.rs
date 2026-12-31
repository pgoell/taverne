//! Whether a prompt still starts with the one the turn before sent, which is
//! what a provider's cache needs to read that prompt's prefix back.

use super::super::message::{Message, Source};

/// Where a prompt stopped starting with the one before it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Break {
    /// The index of the first message that differs. A break past the deepest
    /// cache breakpoint costs nothing, so a caller weighs it against that.
    pub at: usize,
    /// What put the message at that index in the earlier prompt.
    pub was: Source,
    /// What put the message there now, `None` when the prompt ends sooner.
    pub now: Option<Source>,
}

/// The first message of `current` that is not the one `previous` sent at its
/// place, as the provider sees it: role, name and text. `None` when `current`
/// starts with all of `previous`, which a turn that only added to the end
/// does.
pub fn broken(previous: &[Message], current: &[Message]) -> Option<Break> {
    let at = previous
        .iter()
        .zip(current)
        .position(|(before, now)| !same(before, now))
        .or_else(|| (current.len() < previous.len()).then_some(current.len()))?;
    Some(Break {
        at,
        was: previous[at].source.clone(),
        now: current.get(at).map(|message| message.source.clone()),
    })
}

fn same(before: &Message, now: &Message) -> bool {
    before.role == now.role
        && before.name == now.name
        && before.text == now.text
        && before.calls == now.calls
        && before.call_id == now.call_id
}
