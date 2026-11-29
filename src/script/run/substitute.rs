use super::Runtime;
use super::scope::ScopeId;
use super::value::Value;
use crate::prompt::macros::engine::evaluate;

impl Runtime<'_> {
    /// Resolves the macros of one argument, just before the command runs, so
    /// that the body of a loop sees a fresh value on every pass.
    ///
    /// `{{pipe}}`, `{{var::name}}` and the scope's own macros resolve against
    /// the scope chain and what they answer is never scanned again. Everything
    /// else goes to the macro engine, which resolves it against the run's
    /// context and variables (`SlashCommandClosure.js#substituteParams`).
    ///
    /// The answer is a list because a macro can answer a closure, which cannot
    /// be spliced into a string: the text around it becomes parts of its own.
    pub fn substitute(&mut self, text: &str, scope: ScopeId) -> Vec<Value> {
        let macros = sorted(self.scopes().macros(scope));
        let chars: Vec<char> = text.chars().collect();
        let mut parts: Vec<Value> = Vec::new();
        let mut done = String::new();
        let mut pending = String::new();
        let mut at = 0;
        while at < chars.len() {
            let Some(end) = token_end(&chars, at) else {
                pending.push(chars[at]);
                at += 1;
                continue;
            };
            let inner: String = chars[at + 2..end - 2].iter().collect();
            let name = self.resolved_name(&inner, scope);
            let Some(value) = self.scoped(&name, scope, &macros) else {
                pending.push_str("{{");
                pending.push_str(&name);
                pending.push_str("}}");
                at = end;
                continue;
            };
            done.push_str(&self.engine(&pending));
            pending.clear();
            match value {
                Value::Closure(closure) => {
                    if !done.is_empty() {
                        parts.push(Value::Text(unescaped(&done)));
                        done.clear();
                    }
                    parts.push(Value::Closure(closure));
                }
                Value::Text(text) => done.push_str(&text),
            }
            at = end;
        }
        done.push_str(&self.engine(&pending));
        if parts.is_empty() {
            return vec![Value::Text(unescaped(&done))];
        }
        if !done.is_empty() {
            parts.push(Value::Text(unescaped(&done)));
        }
        parts
    }

    fn engine(&mut self, text: &str) -> String {
        if text.is_empty() {
            return String::new();
        }
        let setting = &mut self.setting;
        evaluate(text, setting.context, setting.variables)
    }

    /// The name inside one `{{…}}`, with the macros nested in it resolved
    /// once, through the scope chain and the engine alike, as SillyTavern's
    /// current engine resolves an argument's macros before the call.
    fn resolved_name(&mut self, inner: &str, scope: ScopeId) -> String {
        if !inner.contains("{{") {
            return inner.to_owned();
        }
        self.substitute(inner, scope)
            .iter()
            .map(Value::text)
            .collect()
    }

    /// What the scope chain answers for one `{{…}}` named `name`, or `None`
    /// when the name is not one of its own and the macro engine is to read it.
    fn scoped(&mut self, name: &str, scope: ScopeId, macros: &[(String, Value)]) -> Option<Value> {
        if name == "pipe" {
            return Some(self.scopes().pipe(scope));
        }
        if let Some(rest) = name.strip_prefix("var::") {
            let (held, index) = match rest.split_once("::") {
                Some((held, index)) => (held, Some(index)),
                None => (rest, None),
            };
            return Some(self.scopes().get(scope, held, index).unwrap_or_default());
        }
        macros
            .iter()
            .find(|(key, _)| answers(key, name))
            .map(|(_, value)| value.clone())
    }
}

/// Where the `{{…}}` starting at `at` ends, counting its nested braces, or
/// `None` when no macro starts there or none closes.
fn token_end(chars: &[char], at: usize) -> Option<usize> {
    let opens = |at: usize| chars.get(at) == Some(&'{') && chars.get(at + 1) == Some(&'{');
    let closes = |at: usize| chars.get(at) == Some(&'}') && chars.get(at + 1) == Some(&'}');
    if !opens(at) {
        return None;
    }
    let mut depth = 1usize;
    let mut index = at + 2;
    while index + 1 < chars.len() {
        if opens(index) {
            depth += 1;
            index += 2;
        } else if closes(index) {
            depth -= 1;
            index += 2;
            if depth == 0 {
                return Some(index);
            }
        } else {
            index += 1;
        }
    }
    None
}

/// The scope's macros with the ones that hold no `*` first, so an exact name
/// beats a wildcard, as SillyTavern sorts `macroList`.
fn sorted(mut macros: Vec<(String, Value)>) -> Vec<(String, Value)> {
    macros.sort_by_key(|(key, _)| key.contains('*'));
    macros
}

/// Whether the macro `key` answers for `name`. A `*` in one of the key's
/// `::`-separated parts stands for anything in that part, which is how
/// `arg::*` answers every `{{arg::…}}` a Quick Reply was not given.
fn answers(key: &str, name: &str) -> bool {
    let (mut keys, mut names) = (key.split("::"), name.split("::"));
    loop {
        match (keys.next(), names.next()) {
            (None, None) => return true,
            (Some(key), Some(name)) if part_answers(key, name) => {}
            _ => return false,
        }
    }
}

fn part_answers(key: &str, name: &str) -> bool {
    match key.split_once('*') {
        None => key == name,
        Some((before, after)) => {
            name.len() >= before.len() + after.len()
                && name.starts_with(before)
                && name.ends_with(after)
        }
    }
}

/// `\{` and `\}` as the text they stand for, which SillyTavern unescapes once
/// an argument's macros are resolved.
fn unescaped(text: &str) -> String {
    text.replace("\\{", "{").replace("\\}", "}")
}
