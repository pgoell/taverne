use std::cell::RefCell;

use super::Runtime;
use super::scope::{ScopeId, Scopes};
use super::value::Value;
use crate::prompt::macros::engine::{Dynamic, evaluate_dynamic};

/// What a closure a macro answers stands as in the engine's output until the
/// text is split around it (`SlashCommandClosure.js` `CLOSURE_BOUNDARY`).
const BOUNDARY: char = '\u{FFF0}';

impl Runtime<'_> {
    /// Resolves the macros of one argument, just before the command runs, so
    /// that the body of a loop sees a fresh value on every pass.
    ///
    /// One pass of the macro engine, with `{{pipe}}`, `{{var::name}}` and the
    /// scope's own macros answered from the scope chain as dynamic macros, so
    /// what they answer is text the engine never scans again
    /// (`SlashCommandClosure.js#substituteParams`).
    ///
    /// The answer is a list because a macro can answer a closure, which cannot
    /// be spliced into a string: the text around it becomes parts of its own.
    pub fn substitute(&mut self, text: &str, scope: ScopeId) -> Vec<Value> {
        let mut macros = self.scopes.macros(scope);
        macros.sort_by_key(|(key, _)| key.contains('*'));
        let answers = Answers {
            scopes: &self.scopes,
            scope,
            macros,
            closures: RefCell::new(Vec::new()),
        };
        let setting = &mut self.setting;
        let text = evaluate_dynamic(
            text,
            setting.context,
            setting.variables,
            &|value| value,
            Some(&answers),
        );
        let closures = answers.closures.into_inner();
        if closures.is_empty() {
            return vec![Value::Text(text)];
        }
        split(&text, &closures)
    }
}

/// The scope chain, answering the engine's dynamic macros for one argument.
struct Answers<'a> {
    scopes: &'a Scopes,
    scope: ScopeId,
    macros: Vec<(String, Value)>,
    closures: RefCell<Vec<Value>>,
}

impl Dynamic for Answers<'_> {
    fn knows(&self, name: &str) -> bool {
        name == "pipe"
            || name == "var"
            || self
                .macros
                .iter()
                .any(|(key, _)| key.split("::").next() == Some(name))
    }

    fn answer(&self, name: &str, args: &[String]) -> String {
        let value = match name {
            "pipe" => self.scopes.pipe(self.scope),
            "var" => {
                let Some(held) = args.first() else {
                    return String::new();
                };
                let index = args.get(1).map(String::as_str);
                self.scopes.get(self.scope, held, index).unwrap_or_default()
            }
            _ => self
                .macros
                .iter()
                .find(|(key, _)| matches(key, name, args))
                .map(|(_, value)| value.clone())
                .unwrap_or_default(),
        };
        match value {
            Value::Text(text) => text,
            closure @ Value::Closure(_) => {
                let mut closures = self.closures.borrow_mut();
                closures.push(closure);
                format!("{BOUNDARY}{}{BOUNDARY}", closures.len() - 1)
            }
        }
    }
}

/// Whether the scope macro `key` answers `{{name::args…}}`: the same name and
/// as many arguments, each equal or a `*` in the key, which is how `arg::*`
/// answers every `{{arg::…}}` a Quick Reply was not given.
fn matches(key: &str, name: &str, args: &[String]) -> bool {
    let mut parts = key.split("::");
    if parts.next() != Some(name) {
        return false;
    }
    let wanted: Vec<&str> = parts.collect();
    wanted.len() == args.len()
        && wanted
            .iter()
            .zip(args)
            .all(|(want, arg)| *want == "*" || want == arg)
}

/// `text` cut around the closures the engine left markers for.
fn split(text: &str, closures: &[Value]) -> Vec<Value> {
    text.split(BOUNDARY)
        .enumerate()
        .filter_map(|(at, part)| {
            if at % 2 == 1
                && let Some(closure) = part.parse::<usize>().ok().and_then(|n| closures.get(n))
            {
                return Some(closure.clone());
            }
            (!part.is_empty()).then(|| Value::Text(part.to_owned()))
        })
        .collect()
}
