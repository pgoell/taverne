//! `/imagine`: the picture the image extension draws, asked for from a
//! script rather than from the composer's menu.

use super::{refused, site};
use crate::api::routes::provider::extensions::sd::picture::drawn;
use crate::extensions::script::commands::{Act, Answer, Call, Command};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::extensions::sd::mode::Mode;

/// The one command the image extension answers.
pub const COMMANDS: &[Command] = &[Command {
    names: &["imagine", "sd", "img", "image"],
    shape: Shape::WHOLE,
    named: &[],
    act: Act::Later(imagine),
}];

/// `/imagine face`, `/imagine a lighthouse at dusk`: draws a picture into the
/// chat and hands its URL down the pipe, as SillyTavern's own returns one.
///
/// SillyTavern's takes a dozen named arguments that override the settings for
/// the one call, all but `negative` and `processing` for a backend taverne
/// does not have. None is read here, so every picture is drawn with the
/// settings as they stand.
fn imagine<'f>(call: &'f mut Call<'_, '_>) -> Answer<'f> {
    Box::pin(async move {
        let (card, chat) = site(call)?;
        let asked = call.text();
        let (mode, text) = wanted(&asked);
        if matches!(mode, Mode::Free) && text.is_empty() {
            return Err(Error::refused(
                "/imagine needs a trigger word or a prompt to draw",
            ));
        }
        let state = call.run.state().clone();
        let picture = call
            .run
            .sink()
            .pause(drawn(&state, &card, &chat, mode, text))
            .await
            .map_err(refused)?;
        Ok(Value::Text(picture.url))
    })
}

/// What the unnamed argument asks for: the mode it names, where the whole of
/// it is one trigger word, and otherwise a free prompt of the whole text, as
/// SillyTavern's `getGenerationType` reads it.
///
/// `free` is no trigger word of SillyTavern's, so `/imagine free` draws a
/// picture of the word rather than asking for a prompt it has not been given.
fn wanted(asked: &str) -> (Mode, &str) {
    let text = asked.trim();
    match Mode::of_trigger(text) {
        Some(Mode::Free) | None => (Mode::Free, text),
        Some(mode) => (mode, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_trigger_word_and_otherwise_a_free_prompt() {
        assert_eq!(wanted(" face "), (Mode::Face, ""));
        assert_eq!(wanted("raw_last"), (Mode::RawLast, ""));
        assert_eq!(
            wanted("a lighthouse at dusk"),
            (Mode::Free, "a lighthouse at dusk")
        );
        assert_eq!(
            wanted("faces in the crowd"),
            (Mode::Free, "faces in the crowd")
        );
        assert_eq!(wanted("free"), (Mode::Free, "free"));
        assert_eq!(wanted("   "), (Mode::Free, ""));
    }
}
