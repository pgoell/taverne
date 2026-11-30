use core::mem;
use core::ops::Range;

use super::cursor::{Cursor, Symbol};
use super::{
    CLOSURE_START, Error, LIST_END, LIST_START, NamedArg, Parser, Problem, QUOTE, Shapes, Value,
};

/// Chars taken from the source, each with the offset it was taken from, so that a
/// macro found in the text can be reported where it was written even though the
/// escapes between them are gone.
#[derive(Default)]
struct Taken {
    chars: Vec<(usize, char)>,
}

impl Taken {
    fn push_from(&mut self, cursor: &mut Cursor) {
        let at = cursor.index();
        if let Some(char) = cursor.take() {
            self.chars.push((at, char));
        }
    }

    fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    fn text(&self) -> String {
        self.chars.iter().map(|&(_, char)| char).collect()
    }

    fn source(&self, from: usize, to: usize) -> Range<usize> {
        let last = to.min(self.chars.len()).saturating_sub(1);
        self.chars[from].0..self.chars[last].0 + 1
    }

    /// Every `{{…}}` in the text, nested macros included, as SillyTavern indexes them.
    fn macros(&self) -> Vec<Range<usize>> {
        let opens = |at: usize| {
            self.chars.get(at).is_some_and(|&(_, char)| char == '{')
                && self.chars.get(at + 1).is_some_and(|&(_, char)| char == '{')
        };
        let closes = |at: usize| {
            self.chars.get(at).is_some_and(|&(_, char)| char == '}')
                && self.chars.get(at + 1).is_some_and(|&(_, char)| char == '}')
        };
        let mut found = Vec::new();
        let mut at = 0;
        while at + 1 < self.chars.len() {
            if !opens(at) {
                at += 1;
                continue;
            }
            let start = at;
            at += 2;
            let mut depth = 1usize;
            let mut end = self.chars.len();
            while at + 1 < self.chars.len() && depth > 0 {
                if opens(at) {
                    depth += 1;
                    at += 2;
                } else if closes(at) {
                    depth -= 1;
                    if depth == 0 {
                        end = at + 2;
                    }
                    at += 2;
                } else {
                    at += 1;
                }
            }
            let content_end = if end == self.chars.len() {
                end
            } else {
                end - 2
            };
            found.push(self.source(start, end));
            at = start + 2;
            while at < content_end && !opens(at) {
                at += 1;
            }
            if at >= content_end {
                at = end;
            }
        }
        found
    }

    /// Where the taken chars came from, or nothing when none were taken.
    fn span(&self) -> Option<Range<usize>> {
        (!self.is_empty()).then(|| self.source(0, self.chars.len()))
    }

    fn into_value(self, span: Range<usize>) -> Value {
        Value::Text {
            text: self.text(),
            macros: self.macros(),
            span,
        }
    }
}

/// The parts of a split unnamed argument, each with whether it was quoted.
///
/// SillyTavern pushes a closure part without a matching quoted flag, so every flag
/// after a closure belongs to the part before it. The trimming and the joining read
/// that shifted list, and so does this.
#[derive(Default)]
struct Parts {
    values: Vec<Value>,
    quoted: Vec<bool>,
}

impl Parts {
    fn push(&mut self, value: Value, quoted: bool) {
        self.values.push(value);
        self.quoted.push(quoted);
    }

    fn push_closure(&mut self, value: Value) {
        self.values.push(value);
    }

    fn was_quoted(&self, at: usize) -> bool {
        self.quoted.get(at).copied().unwrap_or(false)
    }

    /// Drops the whitespace the text picked up before the first part, and the part
    /// itself when nothing is left of it.
    fn trim_first(&mut self) {
        let quoted = self.was_quoted(0);
        let Some(Value::Text { text, .. }) = self.values.first_mut() else {
            return;
        };
        if !quoted {
            *text = text.trim_start().to_owned();
        }
        if text.is_empty() {
            self.values.remove(0);
            if !self.quoted.is_empty() {
                self.quoted.remove(0);
            }
        }
    }

    fn trim_last(&mut self) {
        let quoted = self.was_quoted(self.quoted.len().saturating_sub(1));
        let Some(Value::Text { text, .. }) = self.values.last_mut() else {
            return;
        };
        if !quoted {
            *text = text.trim_end().to_owned();
        }
        if text.is_empty() {
            self.values.pop();
            self.quoted.pop();
        }
    }

    /// Joins everything past the split count back into one value, restoring the
    /// quotes of the parts that had them, as SillyTavern does when quoting left more
    /// parts than the command asked for.
    fn join_tail(&mut self, count: usize) {
        if count + 1 >= self.values.len() {
            return;
        }
        let span = self.values[count].span().start..self.values[self.values.len() - 1].span().end;
        let mut text = String::new();
        let mut macros = Vec::new();
        for (at, value) in self.values.iter().enumerate().skip(count) {
            let part = match value {
                Value::Text {
                    text,
                    macros: found,
                    ..
                } => {
                    macros.extend(found.iter().cloned());
                    text.clone()
                }
                Value::Closure(closure) => {
                    let now = if closure.execute_now { "()" } else { "" };
                    format!("[Closure]{now}")
                }
            };
            if self.was_quoted(at) {
                text.push('"');
                text.push_str(&part);
                text.push('"');
            } else {
                text.push_str(&part);
            }
        }
        self.values.truncate(count);
        self.values.push(Value::Text { text, macros, span });
    }
}

impl<S: Shapes> Parser<'_, S> {
    pub(super) fn test_named_argument(&self) -> bool {
        let rest = &self.cur.chars()[self.cur.index()..];
        let key = rest
            .iter()
            .take_while(|&&char| char.is_ascii_alphanumeric() || char == '_')
            .count();
        key > 0 && rest.get(key) == Some(&'=')
    }

    pub(super) fn named_argument(&mut self) -> Result<NamedArg, Error> {
        let start = self.cur.index();
        let mut name = String::new();
        while self
            .cur
            .char()
            .is_some_and(|char| char.is_ascii_alphanumeric() || char == '_')
        {
            if let Some(char) = self.cur.take() {
                name.push(char);
            }
        }
        self.cur.take();
        let value = if self.cur.test_symbol(CLOSURE_START) {
            Some(Value::Closure(self.closure(false)?))
        } else if self.cur.test_symbol(QUOTE) {
            Some(self.quoted_value()?)
        } else if self.cur.test_symbol(LIST_START) {
            Some(self.list_value()?)
        } else if self.test_value() {
            Some(self.value()?)
        } else {
            None
        };
        Ok(NamedArg {
            name,
            value,
            span: start..self.cur.index(),
        })
    }

    /// Reads a command's unnamed argument.
    ///
    /// Without `split` the argument is one value, except that a closure in it, or a
    /// quoted value at its very start, breaks it into parts. With `split` every
    /// whitespace-separated word is a part, until `count` of them are read and the
    /// rest becomes one value again. `raw_quotes` keeps a leading quoted value as
    /// written instead of unwrapping it.
    pub(super) fn unnamed_argument(
        &mut self,
        split: bool,
        count: Option<usize>,
        raw_quotes: bool,
    ) -> Result<Vec<Value>, Error> {
        let was_split = split;
        let mut split = split;
        let count = count.filter(|&count| count > 0);
        let mut taken = Taken::default();
        if self.cur.jumped() {
            taken.push_from(&mut self.cur);
        }
        let start = self.cur.index();
        let mut is_list = split;
        let mut parts = Parts::default();
        if !split && !raw_quotes && self.cur.test_symbol(QUOTE) {
            is_list = true;
            parts.push(self.quoted_value()?, true);
        }
        while !self.test_command_end()? {
            if split && count.is_some_and(|count| parts.values.len() >= count) {
                split = false;
                if self.cur.test_symbol(QUOTE) {
                    parts.push(self.quoted_value()?, true);
                }
            }
            if self.cur.test_symbol(CLOSURE_START) {
                is_list = true;
                if let Some(span) = taken.span() {
                    parts.push(mem::take(&mut taken).into_value(span), false);
                }
                parts.push_closure(Value::Closure(self.closure(false)?));
                if split {
                    self.cur.discard_whitespace();
                }
            } else if split {
                self.split_part(&mut parts)?;
                self.cur.discard_whitespace();
            } else {
                taken.push_from(&mut self.cur);
            }
        }
        if is_list {
            if let Some(span) = taken.span() {
                parts.push(mem::take(&mut taken).into_value(span), false);
            }
            parts.trim_first();
            parts.trim_last();
            if let Some(count) = count.filter(|_| was_split) {
                parts.join_tail(count);
            }
            return Ok(parts.values);
        }
        let span = taken.span().unwrap_or(start..self.cur.index());
        Ok(vec![Value::Text {
            text: taken.text().trim().to_owned(),
            macros: taken.macros(),
            span,
        }])
    }

    fn split_part(&mut self, parts: &mut Parts) -> Result<(), Error> {
        if self.cur.test_symbol(QUOTE) {
            parts.push(self.quoted_value()?, true);
        } else if self.cur.test_symbol(LIST_START) {
            parts.push(self.list_value()?, false);
        } else if self.test_value() {
            parts.push(self.value()?, false);
        } else {
            return Err(self.error(Problem::UnexpectedEndOfUnnamedArgument));
        }
        Ok(())
    }

    pub(super) fn quoted_value(&mut self) -> Result<Value, Error> {
        let start = self.cur.index();
        self.cur.take();
        let mut taken = Taken::default();
        while !self.test_quoted_value_end()? {
            taken.push_from(&mut self.cur);
        }
        self.cur.take();
        Ok(taken.into_value(start..self.cur.index()))
    }

    /// Whether the quoted value ends here. Without `STRICT_ESCAPING` a `|` inside it
    /// ends the command instead, which SillyTavern reports as an error.
    fn test_quoted_value_end(&mut self) -> Result<bool, Error> {
        if self.cur.end_of_text() {
            return Err(self.error(Problem::UnexpectedEndOfQuotedValue));
        }
        if !self.cur.flags().strict_escaping && self.test_command_end()? {
            return Err(self.error(Problem::UnexpectedEndOfQuotedValue));
        }
        Ok(self.cur.test_symbol(QUOTE))
    }

    /// A `[…]` list, kept as the text between its brackets and them.
    fn list_value(&mut self) -> Result<Value, Error> {
        let start = self.cur.index();
        let mut taken = Taken::default();
        taken.push_from(&mut self.cur);
        while !self.test_list_value_end()? {
            taken.push_from(&mut self.cur);
        }
        taken.push_from(&mut self.cur);
        Ok(taken.into_value(start..self.cur.index()))
    }

    fn test_list_value_end(&mut self) -> Result<bool, Error> {
        if self.cur.end_of_text() {
            return Err(self.error(Problem::UnexpectedEndOfListValue));
        }
        Ok(self.cur.test_symbol(LIST_END))
    }

    fn test_value(&mut self) -> bool {
        !self.cur.test_symbol(Symbol::Space)
    }

    pub(super) fn value(&mut self) -> Result<Value, Error> {
        let start = self.cur.index();
        let mut taken = Taken::default();
        if self.cur.jumped() {
            taken.push_from(&mut self.cur);
        }
        while !self.test_value_end()? {
            taken.push_from(&mut self.cur);
        }
        Ok(taken.into_value(start..self.cur.index()))
    }

    fn test_value_end(&mut self) -> Result<bool, Error> {
        if self.cur.test_symbol(Symbol::Space) {
            return Ok(true);
        }
        self.test_command_end()
    }
}
