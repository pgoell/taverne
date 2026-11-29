//! A JavaScript regular expression rewritten into the syntax `fancy-regex`
//! reads, following the grammar of ECMAScript's `RegExp` with its Annex B
//! rules for a pattern without the `u` flag
//! (<https://tc39.es/ecma262/#sec-regexp-regular-expression-objects>,
//! <https://tc39.es/ecma262/#sec-regular-expressions-patterns>).
//!
//! The two dialects agree on most of the grammar and differ in what a
//! character class escape, the dot and a word boundary match, in what an
//! unknown escape means, and in how a backreference to a group that did not
//! take part behaves. Every literal character that is not a letter or a
//! digit is written as `\x{..}`, so no character means more in the output
//! than it did in the input.
//!
//! JavaScript matches UTF-16 code units and Rust matches code points. Outside
//! the `u` flag this differs only for a character outside the Basic
//! Multilingual Plane, which the dot takes whole here and in two halves
//! there.

use std::fmt::Write;

/// `\d`.
const DIGIT: &str = "0-9";

/// `\w`, which stays ASCII in JavaScript.
const WORD: &str = "0-9A-Za-z_";

/// `\s`: JavaScript's `WhiteSpace` and `LineTerminator` together.
const SPACE: &str = r"\x{9}-\x{D}\x{20}\x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}";

/// What the dot matches without the `s` flag: anything but a line terminator.
const DOT: &str = r"[^\x{A}\x{D}\x{2028}\x{2029}]";

/// What the dot matches with the `s` flag.
const DOT_ALL: &str = r"(?s:.)";

/// A class that matches nothing, JavaScript's `[]`.
const NOTHING: &str = r"[^\s\S]";

/// `\b` over JavaScript's ASCII word characters.
const BOUNDARY: &str = "(?:(?<=[0-9A-Za-z_])(?![0-9A-Za-z_])|(?<![0-9A-Za-z_])(?=[0-9A-Za-z_]))";

/// `\B` over the same characters.
const NOT_BOUNDARY: &str =
    "(?:(?<=[0-9A-Za-z_])(?=[0-9A-Za-z_])|(?<![0-9A-Za-z_])(?![0-9A-Za-z_]))";

/// The characters a `u` pattern may escape to stand for themselves.
const SYNTAX: &str = r"^$\.*+?()[]{}|/";

/// The flags that change how a pattern is read rather than how it runs.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Flags {
    /// `u`: the stricter grammar, with `\u{...}` and `\p{...}`.
    pub unicode: bool,
    /// `s`: the dot matches line terminators too.
    pub dot_all: bool,
}

/// A pattern in `fancy-regex` syntax.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Translated {
    pub pattern: String,
    /// How many capturing groups the pattern has.
    pub groups: usize,
    /// The named groups, each with its number. A named group is written as a
    /// plain one, so the names are kept here.
    pub names: Vec<(String, usize)>,
}

/// A pattern JavaScript would refuse, or one `fancy-regex` cannot say.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Invalid;

/// Rewrites `source`, read with `flags`.
pub(super) fn translate(source: &str, flags: Flags) -> Result<Translated, Invalid> {
    let chars: Vec<char> = source.chars().collect();
    let names = named_groups(&chars)?;
    let groups = count_groups(&chars);
    let mut reader = Reader {
        chars: &chars,
        at: 0,
        out: String::new(),
        flags,
        groups,
        names: &names,
    };
    reader.pattern()?;
    Ok(Translated {
        pattern: reader.out,
        groups,
        names,
    })
}

/// The capturing groups in `chars`, counted as JavaScript numbers them.
fn count_groups(chars: &[char]) -> usize {
    let mut count = 0;
    walk_groups(chars, |_, _| count += 1);
    count
}

/// The named groups in `chars` with their numbers. A name used twice is an
/// error, as it is in JavaScript.
fn named_groups(chars: &[char]) -> Result<Vec<(String, usize)>, Invalid> {
    let mut names: Vec<(String, usize)> = Vec::new();
    let mut number = 0;
    let mut twice = false;
    walk_groups(chars, |name, _| {
        number += 1;
        if let Some(name) = name {
            twice |= names.iter().any(|(known, _)| *known == name);
            names.push((name, number));
        }
    });
    if twice { Err(Invalid) } else { Ok(names) }
}

/// Calls `found` for each capturing group's opening parenthesis, with its
/// name if it has one.
fn walk_groups(chars: &[char], mut found: impl FnMut(Option<String>, usize)) {
    let mut at = 0;
    let mut in_class = false;
    while at < chars.len() {
        match chars[at] {
            '\\' => at += 1,
            '[' => in_class = true,
            ']' => in_class = false,
            '(' if !in_class => {
                if chars.get(at + 1) != Some(&'?') {
                    found(None, at);
                } else if chars.get(at + 2) == Some(&'<')
                    && !matches!(chars.get(at + 3), Some('=' | '!'))
                {
                    let name: String = chars[at + 3..].iter().take_while(|c| **c != '>').collect();
                    found(Some(name), at);
                }
            }
            _ => {}
        }
        at += 1;
    }
}

struct Reader<'a> {
    chars: &'a [char],
    at: usize,
    out: String,
    flags: Flags,
    groups: usize,
    names: &'a [(String, usize)],
}

/// One item of a character class: a character, which may end a range, or a
/// set of them, which may not.
enum ClassAtom {
    Char(char),
    Set(String),
}

impl Reader<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn peek_at(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    fn next(&mut self) -> Option<char> {
        let found = self.peek();
        self.at += usize::from(found.is_some());
        found
    }

    fn eat(&mut self, expected: &str) -> bool {
        let matches = expected
            .chars()
            .enumerate()
            .all(|(offset, c)| self.peek_at(offset) == Some(c));
        if matches {
            self.at += expected.chars().count();
        }
        matches
    }

    /// Fails where the `u` grammar refuses what the lenient one reads as a
    /// literal.
    fn lenient(&self) -> Result<(), Invalid> {
        if self.flags.unicode {
            Err(Invalid)
        } else {
            Ok(())
        }
    }

    fn literal(&mut self, c: char) {
        push_literal(&mut self.out, c);
    }

    fn pattern(&mut self) -> Result<(), Invalid> {
        while let Some(c) = self.next() {
            match c {
                '\\' => self.escape()?,
                '[' => self.class()?,
                '.' => self
                    .out
                    .push_str(if self.flags.dot_all { DOT_ALL } else { DOT }),
                '(' => self.group()?,
                ')' | '|' | '^' | '$' | '*' | '+' | '?' => self.out.push(c),
                '{' => self.brace()?,
                '}' | ']' => {
                    self.lenient()?;
                    self.literal(c);
                }
                _ => self.literal(c),
            }
        }
        Ok(())
    }

    fn group(&mut self) -> Result<(), Invalid> {
        if self.peek() != Some('?') {
            self.out.push('(');
            return Ok(());
        }
        for opening in ["?:", "?=", "?!", "?<=", "?<!"] {
            if self.eat(opening) {
                self.out.push('(');
                self.out.push_str(opening);
                return Ok(());
            }
        }
        if self.eat("?<") {
            while self.next().ok_or(Invalid)? != '>' {}
            self.out.push('(');
            return Ok(());
        }
        self.modifiers()
    }

    /// `(?i:...)` and its kin, which turn a flag on or off for one group.
    fn modifiers(&mut self) -> Result<(), Invalid> {
        self.next();
        let mut spec = String::new();
        loop {
            match self.next().ok_or(Invalid)? {
                ':' => break,
                c @ ('i' | 'm' | 's' | '-') => spec.push(c),
                _ => return Err(Invalid),
            }
        }
        if spec.is_empty() || spec == "-" {
            return Err(Invalid);
        }
        write!(self.out, "(?{spec}:").map_err(|_| Invalid)
    }

    /// A `{` that opens a quantifier, or a literal one where the lenient
    /// grammar allows it.
    fn brace(&mut self) -> Result<(), Invalid> {
        let rest: String = self.chars[self.at..].iter().collect();
        if let Some(length) = quantifier_length(&rest) {
            self.out.push('{');
            self.out.extend(&self.chars[self.at..self.at + length]);
            self.at += length;
            return Ok(());
        }
        self.lenient()?;
        self.literal('{');
        Ok(())
    }

    fn escape(&mut self) -> Result<(), Invalid> {
        let c = self.next().ok_or(Invalid)?;
        match c {
            'd' => self.out.push_str("[0-9]"),
            'D' => self.out.push_str("[^0-9]"),
            'w' => write!(self.out, "[{WORD}]").map_err(|_| Invalid)?,
            'W' => write!(self.out, "[^{WORD}]").map_err(|_| Invalid)?,
            's' => write!(self.out, "[{SPACE}]").map_err(|_| Invalid)?,
            'S' => write!(self.out, "[^{SPACE}]").map_err(|_| Invalid)?,
            'b' => self.out.push_str(BOUNDARY),
            'B' => self.out.push_str(NOT_BOUNDARY),
            '1'..='9' => self.backreference(c)?,
            'k' => self.named_backreference()?,
            _ => {
                let found = self.character_escape(c, false)?;
                self.atom(found);
            }
        }
        Ok(())
    }

    fn atom(&mut self, atom: ClassAtom) {
        match atom {
            ClassAtom::Char(c) => self.literal(c),
            ClassAtom::Set(set) => self.out.push_str(&set),
        }
    }

    /// `\1` and on. A number past the last group is an octal escape or the
    /// digit itself, as Annex B reads it.
    fn backreference(&mut self, first: char) -> Result<(), Invalid> {
        let start = self.at - 1;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.at += 1;
        }
        let digits: String = self.chars[start..self.at].iter().collect();
        let number = digits.parse::<usize>().unwrap_or(usize::MAX);
        if number <= self.groups {
            self.reference(number);
            return Ok(());
        }
        self.lenient()?;
        self.at = start + 1;
        if first >= '8' {
            self.literal(first);
        } else {
            let value = self.octal(first);
            self.literal(value);
        }
        Ok(())
    }

    /// A backreference that matches the empty string while its group has not
    /// matched, which is what JavaScript does and `fancy-regex` does not.
    fn reference(&mut self, number: usize) {
        let _ = write!(self.out, "(?({number})\\{number})");
    }

    fn named_backreference(&mut self) -> Result<(), Invalid> {
        if self.names.is_empty() {
            self.lenient()?;
            self.literal('k');
            return Ok(());
        }
        if self.next() != Some('<') {
            return Err(Invalid);
        }
        let mut name = String::new();
        loop {
            match self.next().ok_or(Invalid)? {
                '>' => break,
                c => name.push(c),
            }
        }
        let number = self
            .names
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, number)| *number)
            .ok_or(Invalid)?;
        self.reference(number);
        Ok(())
    }

    /// Up to three octal digits worth at most `\377`, the first already read.
    fn octal(&mut self, first: char) -> char {
        let mut value = first.to_digit(8).unwrap_or(0);
        for _ in 0..2 {
            match self.peek().and_then(|c| c.to_digit(8)) {
                Some(digit) if value * 8 + digit <= 0o377 => {
                    value = value * 8 + digit;
                    self.at += 1;
                }
                _ => break,
            }
        }
        char::from_u32(value).unwrap_or('\0')
    }

    /// An escape that stands for one character, or for a set when it is
    /// `\p{...}`. `in_class` reads it as a class does, where `\b` is a
    /// backspace and `\-` a hyphen.
    fn character_escape(&mut self, c: char, in_class: bool) -> Result<ClassAtom, Invalid> {
        let found = match c {
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'v' => '\u{b}',
            'f' => '\u{c}',
            'b' if in_class => '\u{8}',
            '-' if in_class && self.flags.unicode => '-',
            '0' if !self.peek().is_some_and(|d| d.is_ascii_digit()) => '\0',
            '0'..='9' => {
                self.lenient()?;
                if c >= '8' { c } else { self.octal(c) }
            }
            'c' => self.control()?,
            'x' => self.hex_escape()?,
            'u' => return self.unicode_escape(),
            'p' | 'P' if self.flags.unicode => return self.property(c == 'P'),
            _ if self.flags.unicode && !SYNTAX.contains(c) => return Err(Invalid),
            _ => c,
        };
        Ok(ClassAtom::Char(found))
    }

    /// `\cX`. Without a letter after it, Annex B reads the backslash as itself
    /// and leaves the `c` to be read next.
    fn control(&mut self) -> Result<char, Invalid> {
        match self.peek() {
            Some(letter) if letter.is_ascii_alphabetic() => {
                self.at += 1;
                Ok(char::from(u8::try_from(letter).unwrap_or(0) % 32))
            }
            _ => {
                self.lenient()?;
                self.at -= 1;
                Ok('\\')
            }
        }
    }

    fn hex_escape(&mut self) -> Result<char, Invalid> {
        match self.hex_digits(2) {
            Some(value) => Ok(char::from_u32(value).unwrap_or('\0')),
            None => {
                self.lenient()?;
                Ok('x')
            }
        }
    }

    fn hex_digits(&mut self, count: usize) -> Option<u32> {
        let digits: String = (0..count).map_while(|ahead| self.peek_at(ahead)).collect();
        if digits.chars().count() != count || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        self.at += count;
        u32::from_str_radix(&digits, 16).ok()
    }

    /// `\uXXXX`, a pair of them for a surrogate pair, or `\u{...}` under the
    /// `u` flag. A lone surrogate has no `char`, so it matches nothing.
    fn unicode_escape(&mut self) -> Result<ClassAtom, Invalid> {
        if self.flags.unicode && self.peek() == Some('{') {
            self.at += 1;
            let mut digits = String::new();
            while let Some(c) = self.next() {
                if c == '}' {
                    let value = u32::from_str_radix(&digits, 16).map_err(|_| Invalid)?;
                    return char::from_u32(value).map(ClassAtom::Char).ok_or(Invalid);
                }
                digits.push(c);
            }
            return Err(Invalid);
        }
        let Some(unit) = self.hex_digits(4) else {
            self.lenient()?;
            return Ok(ClassAtom::Char('u'));
        };
        let before_pair = self.at;
        if (0xD800..0xDC00).contains(&unit) && self.eat("\\u") {
            match self.hex_digits(4) {
                Some(low) if (0xDC00..0xE000).contains(&low) => {
                    let value = 0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00);
                    return Ok(char::from_u32(value)
                        .map_or_else(|| ClassAtom::Set(NOTHING.to_owned()), ClassAtom::Char));
                }
                _ => self.at = before_pair,
            }
        }
        Ok(
            char::from_u32(unit)
                .map_or_else(|| ClassAtom::Set(NOTHING.to_owned()), ClassAtom::Char),
        )
    }

    fn property(&mut self, negated: bool) -> Result<ClassAtom, Invalid> {
        if self.next() != Some('{') {
            return Err(Invalid);
        }
        let mut name = String::new();
        loop {
            match self.next().ok_or(Invalid)? {
                '}' => break,
                c if c.is_ascii_alphanumeric() || c == '_' || c == '=' => name.push(c),
                _ => return Err(Invalid),
            }
        }
        let letter = if negated { 'P' } else { 'p' };
        Ok(ClassAtom::Set(format!("\\{letter}{{{name}}}")))
    }

    fn class(&mut self) -> Result<(), Invalid> {
        let negated = self.eat("^");
        if self.eat("]") {
            self.out.push_str(if negated { DOT_ALL } else { NOTHING });
            return Ok(());
        }
        let mut body = String::new();
        loop {
            match self.peek().ok_or(Invalid)? {
                ']' => {
                    self.at += 1;
                    break;
                }
                _ => self.class_item(&mut body)?,
            }
        }
        let caret = if negated { "^" } else { "" };
        let _ = write!(self.out, "[{caret}{body}]");
        Ok(())
    }

    fn class_item(&mut self, body: &mut String) -> Result<(), Invalid> {
        let first = self.class_atom()?;
        let ranged = self.peek() == Some('-') && self.peek_at(1).is_some_and(|c| c != ']');
        if !ranged {
            push_class_atom(body, first);
            return Ok(());
        }
        self.at += 1;
        let last = self.class_atom()?;
        match (first, last) {
            (ClassAtom::Char(low), ClassAtom::Char(high)) => {
                if low > high {
                    return Err(Invalid);
                }
                push_class_char(body, low);
                body.push('-');
                push_class_char(body, high);
            }
            (first, last) => {
                self.lenient()?;
                push_class_atom(body, first);
                push_class_char(body, '-');
                push_class_atom(body, last);
            }
        }
        Ok(())
    }

    fn class_atom(&mut self) -> Result<ClassAtom, Invalid> {
        let c = self.next().ok_or(Invalid)?;
        if c != '\\' {
            return Ok(ClassAtom::Char(c));
        }
        let escaped = self.next().ok_or(Invalid)?;
        let set = |inner: &str, negated: bool| {
            ClassAtom::Set(if negated {
                format!("[^{inner}]")
            } else {
                inner.to_owned()
            })
        };
        Ok(match escaped {
            'd' => set(DIGIT, false),
            'D' => set(DIGIT, true),
            'w' => set(WORD, false),
            'W' => set(WORD, true),
            's' => set(SPACE, false),
            'S' => set(SPACE, true),
            'k' if !self.flags.unicode => ClassAtom::Char('k'),
            _ => self.character_escape(escaped, true)?,
        })
    }
}

/// The length of the quantifier body after a `{`: `n}`, `n,}` or `n,m}`.
fn quantifier_length(rest: &str) -> Option<usize> {
    let close = rest.find('}')?;
    let body = &rest[..close];
    let (low, high) = body.split_once(',').unwrap_or((body, "0"));
    let digits = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit());
    (digits(low) && (high.is_empty() || digits(high))).then_some(close + 1)
}

fn push_literal(out: &mut String, c: char) {
    if c.is_alphanumeric() || c == ' ' {
        out.push(c);
    } else {
        let _ = write!(out, "\\x{{{:X}}}", u32::from(c));
    }
}

fn push_class_char(out: &mut String, c: char) {
    push_literal(out, c);
}

fn push_class_atom(out: &mut String, atom: ClassAtom) {
    match atom {
        ClassAtom::Char(c) => push_class_char(out, c),
        ClassAtom::Set(set) => out.push_str(&set),
    }
}
