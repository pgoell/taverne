use taverne::prompt::macros::context::Context;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::macros::engine::evaluate;

use crate::{fixture, legacy};

/// One call of every macro SillyTavern 1.19.0 registers at startup, in the
/// order its files register them.
///
/// The list was read off that release rather than written by hand: every
/// `MacroRegistry.registerMacro` and `macros.register` of
/// `public/scripts/macros/definitions/*.js`, of `authors-note.js` and
/// `reasoning.js`, and of the three extensions SillyTavern ships and loads
/// itself, `expressions`, `memory` and `stable-diffusion`. The legacy
/// `MacrosParser.registerMacro` each of those files falls back to when the
/// current engine is off registers the same names a second time and is left
/// out, and so is every third-party extension.
///
/// A name the engine does not know stays in the text with its braces, so a row
/// for a macro that is missing fails on the braces alone, whatever the macro
/// would have answered.
const MACROS: &[&str] = &[
    "{{space}}",
    "{{newline}}",
    "{{noop}}",
    "{{trim}}",
    "{{if::1::yes}}",
    "{{else}}",
    "{{input}}",
    "{{maxPrompt}}",
    "{{maxContext}}",
    "{{maxResponse}}",
    "{{reverse::ab}}",
    "{{//::a note}}",
    "{{roll::1d1}}",
    "{{random}}",
    "{{pick}}",
    "{{banned::delve}}",
    "{{outlet::badges}}",
    "{{user}}",
    "{{char}}",
    "{{group}}",
    "{{groupNotMuted}}",
    "{{notChar}}",
    "{{charPrompt}}",
    "{{charInstruction}}",
    "{{charDescription}}",
    "{{charPersonality}}",
    "{{charScenario}}",
    "{{persona}}",
    "{{mesExamplesRaw}}",
    "{{mesExamples}}",
    "{{charDepthPrompt}}",
    "{{charCreatorNotes}}",
    "{{charFirstMessage}}",
    "{{charVersion}}",
    "{{model}}",
    "{{original}}",
    "{{isMobile}}",
    "{{lastMessage}}",
    "{{lastMessageId}}",
    "{{lastUserMessage}}",
    "{{lastCharMessage}}",
    "{{firstIncludedMessageId}}",
    "{{firstDisplayedMessageId}}",
    "{{lastSwipeId}}",
    "{{currentSwipeId}}",
    "{{allChatRange}}",
    "{{time}}",
    "{{date}}",
    "{{weekday}}",
    "{{isotime}}",
    "{{isodate}}",
    "{{datetimeformat::YYYY}}",
    "{{idleDuration}}",
    "{{timeDiff::2024-01-02::2024-01-01}}",
    "{{setvar::n::1}}",
    "{{addvar::n::1}}",
    "{{incvar::n}}",
    "{{decvar::n}}",
    "{{getvar::n}}",
    "{{hasvar::n}}",
    "{{deletevar::n}}",
    "{{setvarkey::n::0::x}}",
    "{{getvarkey::n::0}}",
    "{{setglobalvar::n::1}}",
    "{{addglobalvar::n::1}}",
    "{{incglobalvar::n}}",
    "{{decglobalvar::n}}",
    "{{getglobalvar::n}}",
    "{{hasglobalvar::n}}",
    "{{deleteglobalvar::n}}",
    "{{setglobalvarkey::n::0::x}}",
    "{{getglobalvarkey::n::0}}",
    "{{lastGenerationType}}",
    "{{hasExtension::memory}}",
    "{{systemPrompt}}",
    "{{instructStoryStringPrefix}}",
    "{{instructStoryStringSuffix}}",
    "{{instructUserPrefix}}",
    "{{instructUserSuffix}}",
    "{{instructAssistantPrefix}}",
    "{{instructAssistantSuffix}}",
    "{{instructSystemPrefix}}",
    "{{instructSystemSuffix}}",
    "{{instructFirstAssistantPrefix}}",
    "{{instructLastAssistantPrefix}}",
    "{{instructStop}}",
    "{{instructUserFiller}}",
    "{{instructSystemInstructionPrefix}}",
    "{{instructFirstUserPrefix}}",
    "{{instructLastUserPrefix}}",
    "{{defaultSystemPrompt}}",
    "{{exampleSeparator}}",
    "{{chatStart}}",
    "{{authorsNote}}",
    "{{charAuthorsNote}}",
    "{{defaultAuthorsNote}}",
    "{{reasoningPrefix}}",
    "{{reasoningSuffix}}",
    "{{reasoningSeparator}}",
    "{{defaultExpression}}",
    "{{lastExpression}}",
    "{{availableExpressions}}",
    "{{summary}}",
    "{{charPrefix}}",
    "{{charNegativePrefix}}",
];

/// Every alias of those macros, one call each, in the same order.
const ALIASES: &[&str] = &[
    "{{maxPromptTokens}}",
    "{{maxContextTokens}}",
    "{{maxResponseTokens}}",
    "{{comment::a note}}",
    "{{charIfNotGroup}}",
    "{{description}}",
    "{{personality}}",
    "{{scenario}}",
    "{{creatorNotes}}",
    "{{greeting}}",
    "{{version}}",
    "{{char_version}}",
    "{{idle_duration}}",
    "{{varexists::n}}",
    "{{flushvar::n}}",
    "{{setvarindex::n::0::x}}",
    "{{getvarindex::n::0}}",
    "{{globalvarexists::n}}",
    "{{flushglobalvar::n}}",
    "{{setglobalvarindex::n::0::x}}",
    "{{getglobalvarindex::n::0}}",
    "{{instructInput}}",
    "{{instructOutput}}",
    "{{instructSeparator}}",
    "{{instructFirstOutputPrefix}}",
    "{{instructLastOutputPrefix}}",
    "{{instructFirstInput}}",
    "{{instructLastInput}}",
    "{{instructSystem}}",
    "{{instructSystemPrompt}}",
    "{{chatSeparator}}",
];

/// What SillyTavern 1.19.0 registers, which is what the two lists have to hold
/// for the walk below to mean anything.
const COUNTS: (usize, usize) = (105, 31);

#[test]
fn the_lists_hold_what_sillytavern_registers() {
    assert_eq!((MACROS.len(), ALIASES.len()), COUNTS);
}

#[test]
fn every_macro_and_alias_is_known_to_both_engines() {
    for context in [fixture(), legacy()] {
        let unknown = unknown_in(&context, MACROS);
        assert!(
            unknown.is_empty(),
            "{} of {} macros are unknown under {:?}:\n{}",
            unknown.len(),
            MACROS.len(),
            context.rules,
            unknown.join("\n"),
        );
    }
}

#[test]
fn every_alias_reaches_the_macro_it_belongs_to() {
    for context in [fixture(), legacy()] {
        let unknown = unknown_in(&context, ALIASES);
        assert!(
            unknown.is_empty(),
            "{} of {} aliases are unknown under {:?}:\n{}",
            unknown.len(),
            ALIASES.len(),
            context.rules,
            unknown.join("\n"),
        );
    }
}

/// The calls that are still calls once the engine has run, each with what came
/// out.
fn unknown_in(context: &Context, calls: &[&str]) -> Vec<String> {
    calls
        .iter()
        .filter_map(|call| {
            let got = evaluate(&format!("[{call}]"), context, &mut Variables::default());
            got.contains("{{")
                .then(|| format!("  {call}\n    got {got:?}"))
        })
        .collect()
}
