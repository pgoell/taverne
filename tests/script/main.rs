mod closures;
mod commands;
mod comments;
mod errors;
mod escapes;
mod runtime;

use taverne::extensions::script::parse::{self, Closure, Error, Flags, Shape, Shapes, Value};

/// The commands the tests use, with the shapes SillyTavern 1.19.0 registers for them
/// in `slash-commands.js`, `variables.js` and the Quick Reply extension.
pub fn shapes() -> impl Shapes {
    |name: &str| match name {
        "echo" | "send" | "sendas" | "sys" | "comment" => Some(Shape {
            raw_quotes: true,
            ..Shape::WHOLE
        }),
        "pass"
        | "if"
        | "while"
        | "run"
        | "setvar"
        | "getvar"
        | "setglobalvar"
        | "abort"
        | "speak"
        | "replace"
        | "test"
        | "match"
        | "flushvar"
        | "delay"
        | "input"
        | "do-something-and-return" => Some(Shape::WHOLE),
        "let" | "var" | "times" => Some(Shape::split_count(1)),
        "qr-arg" => Some(Shape::split_count(2)),
        "add" | "mul" | "sub" | "min" | "max" => Some(Shape::SPLIT),
        _ => None,
    }
}

/// Parses with the test shapes and no parser flags set.
pub fn parse(text: &str) -> Result<Closure, Error> {
    parse::parse(text, Flags::default(), &shapes())
}

/// Parses with `STRICT_ESCAPING` already on, as a user's settings can have it.
pub fn parse_strict(text: &str) -> Result<Closure, Error> {
    let flags = Flags {
        strict_escaping: true,
        replace_getvar: false,
    };
    parse::parse(text, flags, &shapes())
}

/// The problem a text fails to parse with.
pub fn problem(text: &str) -> parse::Problem {
    parse(text).expect_err("should not parse").problem
}

/// Every unnamed argument of one executor, with a closure shown as its source.
pub fn unnamed(closure: &Closure, at: usize) -> Vec<String> {
    closure.executors[at].unnamed.iter().map(show).collect()
}

/// Every named argument of one executor, with a bare `key=` shown as an empty value.
pub fn named(closure: &Closure, at: usize) -> Vec<(String, Option<String>)> {
    closure.executors[at]
        .named
        .iter()
        .map(|arg| (arg.name.clone(), arg.value.as_ref().map(show)))
        .collect()
}

/// A value as text, writing a closure the way it was written in the source.
pub fn show(value: &Value) -> String {
    match value {
        Value::Text { text, .. } => text.clone(),
        Value::Closure(closure) => format!("{{:{}:}}", closure.raw_text),
    }
}

/// The one closure an executor was given as an unnamed argument.
pub fn inner(closure: &Closure, at: usize) -> &Closure {
    closure.executors[at]
        .unnamed
        .iter()
        .find_map(|value| match value {
            Value::Closure(inner) => Some(inner),
            Value::Text { .. } => None,
        })
        .expect("an unnamed closure argument")
}
