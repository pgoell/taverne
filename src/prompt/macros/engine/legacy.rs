use super::super::context::variables::Variables;
use super::super::registry::Phase;
use super::{Run, one_pass};

/// Resolves `text` the way the engine before SillyTavern 1.19.0 did: one phase
/// at a time over the whole text, each phase reading what the phases before it
/// wrote.
///
/// Two rules follow from that, and presets written for that engine rely on
/// both. Every `{{setvar}}` runs before any `{{getvar}}`, wherever the two
/// stand in the text. And a macro that writes a macro has it resolved, as long
/// as the name it wrote belongs to a later phase.
///
/// What this does not reproduce is the regular expression each of that engine's
/// macros carried (`evaluateMacros` of `public/scripts/macros.js`). Those read
/// their arguments in shapes of their own, and read nothing nested at all:
/// `{{getvar::{{user}}}}` reached that engine's `{{getvar}}` as the name
/// `{{user`. Here every macro keeps the arguments SillyTavern's current parser
/// gives it, and a macro nested in an argument is resolved once its own phase
/// comes. Neither does this bring back the names that engine did not have: a
/// macro of this registry that is younger than it resolves in the phase that
/// does what it does.
pub(super) fn resolve(text: &str, run: &Run, variables: &mut Variables) -> String {
    Phase::ORDER.iter().fold(text.to_owned(), |text, &phase| {
        one_pass(&text, run, variables, Some(phase))
    })
}
