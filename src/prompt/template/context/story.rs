use std::cell::RefCell;

use super::handlebars::{Scope, Template};
use super::preset::Position;
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::engine;

/// The story string's parameters that the macro [`Context`] does not already
/// carry, or carries in another shape than the story string reads. The
/// character's fields and the names come from the [`Context`], so no caller
/// fills a value twice.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Story {
    /// `{{system}}`: the system prompt.
    pub system: String,
    /// `{{wiBefore}}` and `{{loreBefore}}`: the world info above the
    /// character.
    pub wi_before: String,
    /// `{{wiAfter}}` and `{{loreAfter}}`: the world info below the character.
    pub wi_after: String,
    /// `{{anchorBefore}}`: what an extension injects ahead of the prompt.
    pub anchor_before: String,
    /// `{{anchorAfter}}`: what an extension injects at the top of the prompt.
    pub anchor_after: String,
    /// `{{persona}}`: the persona's description, which `Generate` passes only
    /// when the persona sits in the prompt, so it is not the [`Context`]'s.
    pub persona: String,
    /// `{{mesExamples}}`: the example dialogue as the prompt writes it, which
    /// instruct mode wraps in its sequences.
    pub mes_examples: String,
    /// `{{mesExamplesRaw}}`: the example dialogue before instruct mode wraps
    /// it.
    pub mes_examples_raw: String,
}

/// Whether a rendered story string ends in a newline.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Ending {
    /// Append a newline, unless the story string is empty or already ends in
    /// one.
    Newline,
    /// Leave the story string as it came out.
    AsIs,
}

impl Ending {
    /// What SillyTavern's `renderStoryString` does at the end of the output
    /// (`public/scripts/power-user.js`): a story string that goes into the
    /// chat keeps its own ending, and so does one that instruct mode gives a
    /// suffix of its own.
    ///
    /// `instruct_newline` is SillyTavern's `!instruct.enabled ||
    /// (instruct.wrap && !instruct.story_string_suffix)`, which belongs to the
    /// instruct settings rather than to the context preset, so it comes in as
    /// one answer rather than as three settings this module would have to know
    /// about.
    pub fn of(position: Position, instruct_newline: bool) -> Self {
        if position == Position::InChat || !instruct_newline {
            Self::AsIs
        } else {
            Self::Newline
        }
    }
}

impl Story {
    /// Renders the story string, in the three passes SillyTavern runs.
    ///
    /// First the macros in the parameters: SillyTavern's callers put every
    /// card field through `baseChatReplace` before they build the parameters
    /// (`getCharacterCardFieldsLazy` in `public/script.js`), which resolves
    /// macros and drops every `\r`. The names, the world info and the anchors
    /// skip this pass, because SillyTavern has already resolved those where
    /// they are read.
    ///
    /// Then Handlebars over the template, where a name the parameters do not
    /// carry is resolved as a macro and `{{trim}}` writes itself back.
    ///
    /// Then the macros once more, over the whole output, which is also what
    /// removes `{{trim}}` and the newlines around it. The leading newlines go,
    /// and `ending` decides the trailing one.
    ///
    /// ```
    /// use taverne::prompt::macros::context::Context;
    /// use taverne::prompt::macros::context::variables::Variables;
    /// use taverne::prompt::template::context::handlebars::Template;
    /// use taverne::prompt::template::context::preset::Position;
    /// use taverne::prompt::template::context::story::{Ending, Story};
    ///
    /// let context = Context {
    ///     user: "Ada".to_owned(),
    ///     char: "Bob".to_owned(),
    ///     description: "{{user}}'s friend".to_owned(),
    ///     ..Context::default()
    /// };
    /// let template = Template::parse("{{#if description}}{{description}}{{/if}}{{trim}}").unwrap();
    /// let story = Story::default();
    /// let ending = Ending::of(Position::InPrompt, true);
    /// let mut variables = Variables::default();
    /// assert_eq!(
    ///     story.render(&template, &context, &mut variables, ending),
    ///     "Ada's friend\n",
    /// );
    /// ```
    pub fn render(
        &self,
        template: &Template,
        context: &Context,
        variables: &mut Variables,
        ending: Ending,
    ) -> String {
        let written = {
            let params = Params::new(self, context, variables);
            template.render(&params)
        };
        let resolved = engine::evaluate(&written, context, variables);
        let mut out = resolved.trim_start_matches('\n').to_owned();
        if ending == Ending::Newline && !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out
    }
}

/// The names a story string can read, with the first pass already run over
/// the values that take it. Every name SillyTavern's `storyStringParams`
/// carries is bound, so a template that reads one of them never reaches the
/// macro engine for it, not even when the value is empty.
struct Params<'a> {
    bound: Vec<(&'static str, String)>,
    context: &'a Context,
    /// Behind a cell because [`Scope::unbound`] resolves a name through
    /// `&self`, while the macro it resolves may write a variable.
    variables: RefCell<&'a mut Variables>,
}

impl<'a> Params<'a> {
    fn new(story: &Story, context: &'a Context, variables: &'a mut Variables) -> Self {
        Self {
            bound: vec![
                (
                    "description",
                    resolved(&context.description, context, variables),
                ),
                (
                    "personality",
                    resolved(&context.personality, context, variables),
                ),
                ("persona", resolved(&story.persona, context, variables)),
                ("scenario", resolved(&context.scenario, context, variables)),
                ("system", resolved(&story.system, context, variables)),
                ("char", context.char.clone()),
                ("user", context.user.clone()),
                ("wiBefore", story.wi_before.clone()),
                ("wiAfter", story.wi_after.clone()),
                ("loreBefore", story.wi_before.clone()),
                ("loreAfter", story.wi_after.clone()),
                ("anchorBefore", story.anchor_before.clone()),
                ("anchorAfter", story.anchor_after.clone()),
                (
                    "mesExamples",
                    resolved(&story.mes_examples, context, variables),
                ),
                (
                    "mesExamplesRaw",
                    resolved(&story.mes_examples_raw, context, variables),
                ),
            ],
            context,
            variables: RefCell::new(variables),
        }
    }
}

impl Scope for Params<'_> {
    fn value(&self, name: &str) -> Option<&str> {
        self.bound
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, found)| found.as_str())
    }

    fn unbound(&self, name: &str) -> String {
        let mut variables = self.variables.borrow_mut();
        engine::evaluate(&format!("{{{{{name}}}}}"), self.context, &mut variables)
    }
}

fn resolved(text: &str, context: &Context, variables: &mut Variables) -> String {
    engine::evaluate(text, context, variables).replace('\r', "")
}
