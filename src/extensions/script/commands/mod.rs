/// The commands that read and write the open chat: its messages, its swipes,
/// its metadata and the two variable stores.
pub mod chat;
/// The commands only a browser can run, each sent to the client as an
/// effect.
pub mod client;
/// The commands that ask the model.
pub mod generate;
/// The commands the runtime answers by itself: grammar, flow, scope
/// variables, arithmetic, strings and lists.
pub mod language;
/// The commands over the settings and the files around them: the prompt
/// templates, the connection, the regex scripts, reasoning, the tools and
/// the data bank.
pub mod settings;
/// The commands over the characters, tags, groups, personas and world info.
pub mod stores;

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

use super::parse::{Flags, Shape, Shapes};
use super::run::error::Error;
use super::run::scope::ScopeId;
use super::run::value::Value;
use super::run::{Finished, Runtime};

/// What a command that waits answers: its value, once it has one.
pub type Answer<'a> = Pin<Box<dyn Future<Output = Result<Value, Error>> + Send + 'a>>;

/// How a command runs.
///
/// Most commands answer from their arguments alone, so they are plain
/// functions and read as such. A command that waits on a timer, a closure, the
/// model or the client takes the other arm.
#[derive(Debug)]
pub enum Act {
    /// The command answers without waiting.
    Now(fn(&mut Call<'_, '_>) -> Result<Value, Error>),
    /// The command waits before it answers.
    Later(for<'f, 'c, 'r> fn(&'f mut Call<'c, 'r>) -> Answer<'f>),
}

/// What a named argument of a command takes.
///
/// The parser accepts any `key=value`, so nothing here gates a call. It is
/// what the command input completes against, which is why SillyTavern's
/// scripts are writable at all
/// (`public/scripts/slash-commands/SlashCommandArgument.js`).
#[derive(Clone, Copy, Debug)]
pub struct Arg {
    /// The argument's name, without its `=`.
    pub name: &'static str,
    /// What kind of value it takes.
    pub kind: Kind,
    /// Whether a call has to write it.
    pub required: bool,
    /// The values it takes, for an argument that takes a fixed set, and
    /// nothing for one that takes any value.
    pub values: &'static [&'static str],
}

impl Arg {
    /// An optional argument that takes any text.
    #[must_use]
    pub const fn text(name: &'static str) -> Self {
        Self {
            name,
            kind: Kind::Text,
            required: false,
            values: &[],
        }
    }

    /// The same argument, required.
    #[must_use]
    pub const fn needed(self) -> Self {
        Self {
            required: true,
            ..self
        }
    }

    /// The same argument, of `kind`.
    #[must_use]
    pub const fn of(self, kind: Kind) -> Self {
        Self { kind, ..self }
    }

    /// The same argument, taking one of `values`.
    #[must_use]
    pub const fn among(self, values: &'static [&'static str]) -> Self {
        Self { values, ..self }
    }
}

/// What kind of value a named argument takes, which the command input shows
/// and completes by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Any text.
    Text,
    /// A number.
    Number,
    /// `on` or `off`, as [`is_on`] and [`is_off`] read them.
    Bool,
    /// A JSON list, or a text the command splits.
    List,
    /// A JSON object.
    Dictionary,
    /// The name of a variable, which completes against the chat's.
    VarName,
    /// A closure, `{: ... :}`.
    Closure,
}

impl Kind {
    /// The name the command input knows the kind by.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Number => "number",
            Self::Bool => "bool",
            Self::List => "list",
            Self::Dictionary => "dictionary",
            Self::VarName => "var_name",
            Self::Closure => "closure",
        }
    }
}

const AS_TYPE: Arg = Arg::text("as").among(&[
    "string",
    "number",
    "boolean",
    "list",
    "dictionary",
    "null",
    "int",
    "float",
    "bool",
    "array",
    "dict",
    "object",
    "undefined",
    "none",
]);

/// One command of the registry: the names it answers to, what the parser has
/// to know about its unnamed argument, its named arguments, and what it does.
///
/// A group is a `&'static [Command]` in a module of its own, which
/// [`Registry::add`] takes in one call, so a new group costs one line here.
#[derive(Debug)]
pub struct Command {
    /// The command's name first, then its aliases, each without its `/`.
    pub names: &'static [&'static str],
    /// What the parser does with the command's unnamed argument.
    pub shape: Shape,
    /// The fixed `key=value` arguments the command input can complete.
    pub named: &'static [Arg],
    /// What running it does.
    pub act: Act,
}

impl Command {
    /// The name the command is registered under.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.names.first().copied().unwrap_or_default()
    }
}

/// One call of one command: its arguments as the runtime resolved them, and
/// the run they belong to.
pub struct Call<'c, 'r> {
    /// The name the call was written with, which may be an alias.
    pub name: String,
    /// The `key=value` arguments.
    pub named: Args,
    /// The unnamed argument. A command whose [`Shape`] splits it gets one part
    /// per value; every other command gets one value, or several when a
    /// closure stands among them.
    pub unnamed: Vec<Value>,
    /// Whether the call was given an unnamed argument at all, which is
    /// SillyTavern's `_hasUnnamedArgument`: `/var key=x` reads while
    /// `/var key=x 1` writes.
    pub has_unnamed: bool,
    /// The parser flags in force where the call was written.
    pub flags: Flags,
    /// The scope the call runs in.
    pub scope: ScopeId,
    /// The run the call belongs to.
    pub run: &'c mut Runtime<'r>,
}

impl Call<'_, '_> {
    /// The unnamed argument as one string, which is how a command that does
    /// not split it is given it.
    #[must_use]
    pub fn text(&self) -> String {
        self.unnamed.iter().map(Value::text).collect()
    }

    /// The parts of the unnamed argument joined by `between`, which is how
    /// `/if` and `/let` read what is left after the parts they take apart.
    #[must_use]
    pub fn joined(&self, between: &str) -> String {
        self.unnamed
            .iter()
            .map(Value::text)
            .collect::<Vec<_>>()
            .join(between)
    }

    /// The first part of the unnamed argument, or the empty string.
    #[must_use]
    pub fn first(&self) -> Value {
        self.unnamed.first().cloned().unwrap_or_default()
    }

    /// Runs `closure` in a scope under this call's, and answers its pipe and
    /// whether a `/break` left it.
    pub fn enter<'a>(
        &'a mut self,
        closure: &Value,
        provided: Vec<(String, Value)>,
        macros: Vec<(String, Value)>,
    ) -> Pin<Box<dyn Future<Output = Result<Finished, Error>> + Send + 'a>> {
        let held = closure.as_closure().cloned();
        let scope = self.scope;
        Box::pin(async move {
            let Some(held) = held else {
                return Err(Error::refused("the argument is not a closure"));
            };
            self.run.call(held, Some(scope), provided, macros).await
        })
    }
}

/// The `key=value` arguments of one call, in the order they were written.
#[derive(Debug, Default)]
pub struct Args(Vec<(String, Value)>);

impl Args {
    /// The arguments as the runtime resolved them.
    #[must_use]
    pub fn new(given: Vec<(String, Value)>) -> Self {
        Self(given)
    }

    /// The value of `name`, the last one when it was written twice, which is
    /// what SillyTavern's `assign` leaves in place.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0
            .iter()
            .rev()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value)
    }

    /// The value of the first of `names` that was written, which is how
    /// `/if` takes `left`, `a`, `first` or `x` for one operand.
    #[must_use]
    pub fn any(&self, names: &[&str]) -> Option<&Value> {
        names.iter().find_map(|name| self.get(name))
    }

    /// The value of `name` as text.
    #[must_use]
    pub fn text(&self, name: &str) -> Option<String> {
        self.get(name).map(Value::text)
    }

    /// Whether `name` was written at all.
    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// Whether `name` reads as off, SillyTavern's `isFalseBoolean`. A name
    /// that was not written is not off.
    #[must_use]
    pub fn is_off(&self, name: &str) -> bool {
        self.text(name).is_some_and(|value| is_off(&value))
    }

    /// Whether `name` reads as on, SillyTavern's `isTrueBoolean`.
    #[must_use]
    pub fn is_on(&self, name: &str) -> bool {
        self.text(name).is_some_and(|value| is_on(&value))
    }

    /// Every argument, in the order written, for a command that passes them on.
    #[must_use]
    pub fn all(&self) -> &[(String, Value)] {
        &self.0
    }
}

/// SillyTavern's `isFalseBoolean`.
#[must_use]
pub fn is_off(value: &str) -> bool {
    ["off", "false", "0"].contains(&value.trim().to_lowercase().as_str())
}

/// SillyTavern's `isTrueBoolean`.
#[must_use]
pub fn is_on(value: &str) -> bool {
    ["on", "true", "1"].contains(&value.trim().to_lowercase().as_str())
}

/// Every command a run can call, by name and by alias.
///
/// The registry is also what the parser looks names up in, because
/// SillyTavern refuses an unknown command while parsing and needs each
/// command's [`Shape`] to read its arguments.
#[derive(Debug, Default)]
pub struct Registry {
    known: HashMap<&'static str, &'static Command>,
}

impl Registry {
    /// Adds every command of every group, each under its name and each of its
    /// aliases. A name already registered keeps the command it had, so a group
    /// added later cannot take a name out from under an earlier one.
    pub fn add(&mut self, groups: &[&'static [Command]]) {
        for group in groups {
            for command in *group {
                for name in command.names {
                    self.known.entry(name).or_insert(command);
                }
            }
        }
    }

    /// The command `name` calls, or `None` when there is none.
    #[must_use]
    pub fn look_up(&self, name: &str) -> Option<&'static Command> {
        self.known.get(name).copied()
    }

    /// Every name the registry answers to, sorted, for the frontend's
    /// completion of a command name.
    #[must_use]
    pub fn names(&self) -> Vec<&'static str> {
        let mut found: Vec<&'static str> = self.known.keys().copied().collect();
        found.sort_unstable();
        found
    }
}

impl Shapes for Registry {
    fn shape(&self, name: &str) -> Option<Shape> {
        self.look_up(name).map(|command| command.shape)
    }
}

/// The registry a run uses: every group the server has.
///
/// A group added later is one `add` call, and one `pub mod` above. The quick
/// reply commands sit with the rest of that module instead, since they are
/// what its sets and runs are for.
#[must_use]
pub fn registry() -> Registry {
    let mut registry = Registry::default();
    registry.add(language::GROUPS);
    registry.add(chat::GROUPS);
    registry.add(client::GROUPS);
    registry.add(generate::GROUPS);
    registry.add(settings::GROUPS);
    registry.add(stores::GROUPS);
    registry.add(crate::extensions::script::quick_replies::commands::GROUPS);
    registry
}
