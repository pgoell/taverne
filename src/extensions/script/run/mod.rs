/// What a run tells its reader, and the signal that ends it.
pub mod effect;
/// Why a run stopped.
pub mod error;
/// The scope chain a run keeps its `/let` variables in.
pub mod scope;
mod substitute;
/// What a command is given and what it hands down the pipe.
pub mod value;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use effect::{Abort, Sink};
use error::{Error, Spot};
use scope::ScopeId;
use value::Value;

use super::commands::{Act, Args, Call, Registry};
use super::parse::{self, Closure, Flags, Kind, NamedArg, Shape, Shapes};
use crate::api::state::Shared;
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::store::chats::Folder;
use scope::Scopes;

/// How deeply closures may call each other. SillyTavern has no limit and
/// overflows its stack; a server runs scripts it did not write.
const MAX_DEPTH: usize = 64;

/// Default cap on total command steps executed in one script run.
pub const DEFAULT_MAX_STEPS: usize = 10_000;

/// Execution limits for one STscript run: a step ceiling across closures and
/// loops, and an optional active wall-clock timeout that pauses while waiting
/// on client input effects and provider/outbound calls.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Budget {
    pub max_steps: usize,
    pub timeout: Option<Duration>,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            max_steps: DEFAULT_MAX_STEPS,
            timeout: None,
        }
    }
}

/// What a command that waits answers, which the executor also answers so that
/// a closure can call a closure.
pub type Running<'a, T> = Pin<Box<dyn Future<Output = Result<T, Error>> + Send + 'a>>;

/// How a closure ended: the value it leaves in the pipe, and whether a
/// `/break` left it, which is what tells `/while` and `/times` to stop.
#[derive(Clone, Debug)]
pub struct Finished {
    /// The pipe as the closure left it.
    pub pipe: Value,
    /// Whether a `/break` ended it.
    pub broke: bool,
}

/// Which chat a run belongs to, which the commands that read and write a chat
/// need. `card` is `None` for a group chat, whose chats lie together.
#[derive(Clone, Debug, Default)]
pub struct Site {
    /// The card's file name without `.png`, or `None` for a group chat.
    pub card: Option<String>,
    /// The chat's file name without `.jsonl`.
    pub chat: String,
}

impl Site {
    /// The folder the chat lies in: the card's chats, or the one every group
    /// chat shares.
    #[must_use]
    pub fn folder(&self) -> Folder<'_> {
        self.card.as_deref().map_or(Folder::Group, Folder::Card)
    }
}

/// Everything a run reads and writes outside its own scopes.
///
/// The two variable stores arrive as one [`Variables`], the same value the
/// macro engine takes, so `/setvar` and `{{getvar}}` in a prompt built during
/// the run cannot disagree. The caller saves the two stores when the run ends.
pub struct Setting<'a> {
    /// Every command the run can call, which is also what the parser looks
    /// names up in.
    pub registry: &'a Registry,
    /// The chat's own variables and the ones every chat shares.
    pub variables: &'a mut Variables,
    /// What the macros in the run's arguments resolve against.
    pub context: &'a Context,
    /// The data folder and the provider, for the commands that reach them.
    pub state: &'a Shared,
    /// Where the run's events go.
    pub sink: &'a Sink,
    /// The signal that ends the run.
    pub abort: Abort,
    /// Which chat the run belongs to.
    pub site: Site,
    /// The parser flags the run starts with, from the user's settings.
    pub flags: Flags,
}

/// One run of one script.
pub struct Runtime<'a> {
    setting: Setting<'a>,
    scopes: Scopes,
    source: String,
    budget: Budget,
    steps: usize,
    started: Instant,
}

impl<'a> Runtime<'a> {
    /// A run in `setting`, which has parsed and run nothing yet.
    #[must_use]
    pub fn new(setting: Setting<'a>) -> Self {
        let budget = setting.state.script_budget();
        Self {
            setting,
            scopes: Scopes::default(),
            source: String::new(),
            budget,
            steps: 0,
            started: Instant::now(),
        }
    }

    /// Fails with [`Error::TimedOut`] once active (non-suspended) execution
    /// time exceeds this run's timeout budget, when one is configured.
    pub(crate) fn check_timeout(&self) -> Result<(), Error> {
        let Some(limit) = self.budget.timeout else {
            return Ok(());
        };
        if self.active() > limit {
            return Err(Error::TimedOut {
                limit_ms: u64::try_from(limit.as_millis()).unwrap_or(u64::MAX),
            });
        }
        Ok(())
    }

    /// The active time this run has left, when a timeout is configured.
    pub(crate) fn remaining(&self) -> Option<Duration> {
        Some(self.budget.timeout?.saturating_sub(self.active()))
    }

    fn active(&self) -> Duration {
        self.started
            .elapsed()
            .saturating_sub(self.setting.sink.suspended())
    }

    fn tick(&mut self) -> Result<(), Error> {
        self.check_timeout()?;
        self.steps = self.steps.saturating_add(1);
        if self.steps > self.budget.max_steps {
            return Err(Error::StepLimitExceeded {
                limit: self.budget.max_steps,
            });
        }
        Ok(())
    }

    /// Parses `script` and runs it, answering the value its last command left
    /// in the pipe.
    ///
    /// ```
    /// use taverne::api::state::Shared;
    /// use taverne::prompt::macros::context::Context;
    /// use taverne::prompt::macros::context::variables::Variables;
    /// use taverne::extensions::script::commands::registry;
    /// use taverne::extensions::script::parse::Flags;
    /// use taverne::extensions::script::run::effect::{Abort, Sink};
    /// use taverne::extensions::script::run::{Runtime, Setting, Site};
    /// use taverne::store::data_dir::DataDir;
    ///
    /// # let block = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    /// # block.block_on(async {
    /// let registry = registry();
    /// let mut variables = Variables::default();
    /// let context = Context::default();
    /// let data = DataDir::open(&std::env::temp_dir()).unwrap();
    /// let state = Shared::new(data, "http://127.0.0.1:1/api/v1");
    /// let (out, _events) = tokio::sync::mpsc::channel(64);
    /// let sink = Sink::new(out);
    /// let mut runtime = Runtime::new(Setting {
    ///     registry: &registry,
    ///     variables: &mut variables,
    ///     context: &context,
    ///     state: &state,
    ///     sink: &sink,
    ///     abort: Abort::default(),
    ///     site: Site::default(),
    ///     flags: Flags::default(),
    /// });
    /// let pipe = runtime.script("/let x 2 | /mul {{var::x}} 3").await.unwrap();
    /// assert_eq!(pipe.text(), "6");
    /// # });
    /// ```
    pub async fn script(&mut self, script: &str) -> Result<Value, Error> {
        self.scoped(script, Vec::new()).await
    }

    /// The same, with `macros` readable in the run's own scope, which is how
    /// a quick reply's arguments reach its script as `{{arg::name}}`.
    pub async fn scoped(
        &mut self,
        script: &str,
        macros: Vec<(String, Value)>,
    ) -> Result<Value, Error> {
        self.source = script.to_owned();
        let closure = parse::parse(script, self.setting.flags, self.setting.registry)?;
        let finished = self
            .call(Arc::new(closure), None, Vec::new(), macros)
            .await?;
        Ok(finished.pipe)
    }

    /// The chat's and the shared variables, which the variable commands read
    /// and write and the macro engine reads along with them.
    pub fn variables(&mut self) -> &mut Variables {
        self.setting.variables
    }

    /// What the macros in an argument resolve against.
    #[must_use]
    pub fn context(&self) -> &Context {
        self.setting.context
    }

    /// The data folder and the provider.
    #[must_use]
    pub fn state(&self) -> &Shared {
        self.setting.state
    }

    /// Which chat the run belongs to.
    #[must_use]
    pub fn site(&self) -> &Site {
        &self.setting.site
    }

    /// Names the chat the run belongs to afresh, which `/renamechat` does
    /// after it has renamed the file, so the steps after it and the caller
    /// that saves the chat's variables reach the new name.
    pub fn renamed(&mut self, chat: String) {
        self.setting.site.chat = chat;
    }

    /// Names the character the run's chat belongs to afresh, which
    /// `/rename-char` does after it has moved that character's chats into
    /// the folder of the new name.
    pub fn moved(&mut self, card: String) {
        self.setting.site.card = Some(card);
    }

    /// Where the run's events go, and where an effect's answer comes back.
    #[must_use]
    pub fn sink(&self) -> &Sink {
        self.setting.sink
    }

    /// The signal that ends the run, which `/abort` sets.
    #[must_use]
    pub fn abort(&self) -> &Abort {
        &self.setting.abort
    }

    /// Every command the run can call, which `/closure-deserialize` parses
    /// against.
    #[must_use]
    pub fn registry(&self) -> &Registry {
        self.setting.registry
    }

    /// The scope chain, which `/let` and `/var` write into.
    pub fn scopes(&mut self) -> &mut Scopes {
        &mut self.scopes
    }

    /// Runs `closure` in a scope under `parent`, binding its declared
    /// parameters against the new scope and `provided` against the chain, as
    /// SillyTavern binds the two lists.
    ///
    /// A provided name no scope in the chain holds is declared in the new
    /// scope, which is how a tool's arguments reach its action: SillyTavern's
    /// `/tools-register` binds them with `letVariable` on the closure's own
    /// scope, under names such as `arg.message` that nothing declared.
    pub fn call<'s>(
        &'s mut self,
        closure: Arc<Closure>,
        parent: Option<ScopeId>,
        provided: Vec<(String, Value)>,
        macros: Vec<(String, Value)>,
    ) -> Running<'s, Finished> {
        Box::pin(async move {
            self.tick()?;
            if self.scopes.depth() >= MAX_DEPTH {
                return Err(Error::TooDeep);
            }
            let mark = self.scopes.depth();
            let scope = self.scopes.push(parent);
            let finished = self.inside(&closure, scope, provided, macros).await;
            self.scopes.unwind(mark);
            finished
        })
    }

    async fn inside(
        &mut self,
        closure: &Closure,
        scope: ScopeId,
        provided: Vec<(String, Value)>,
        macros: Vec<(String, Value)>,
    ) -> Result<Finished, Error> {
        for (key, value) in macros {
            self.scopes.set_macro(scope, &key, value, true);
        }
        for argument in &closure.arguments {
            let value = self.argument(argument, scope).await?;
            if self.scopes.declare(scope, &argument.name, value).is_err() {
                return Err(Error::refused(format!(
                    "variable named \"{}\" already exists",
                    argument.name
                )));
            }
        }
        for (name, value) in provided {
            if self
                .scopes
                .set(scope, &name, value.clone(), None, None)
                .is_err()
            {
                let _fresh = self.scopes.declare(scope, &name, value);
            }
        }
        if closure.executors.is_empty() {
            self.scopes.set_pipe(scope, Value::default());
        }
        let broke = self.steps(closure, scope).await?;
        Ok(Finished {
            pipe: self.scopes.pipe(scope),
            broke,
        })
    }

    /// Runs the closure's commands in order, answering whether a `/break`
    /// ended it.
    async fn steps(&mut self, closure: &Closure, scope: ScopeId) -> Result<bool, Error> {
        for (at, step) in closure.executors.iter().enumerate() {
            if let Some(stopped) = self.setting.abort.failure() {
                return Err(stopped);
            }
            self.tick()?;
            if step.kind == Kind::BreakPoint {
                continue;
            }
            let shape = self.shape_of(step);
            let (unnamed, has_unnamed) = self.unnamed(step, shape, scope, at == 0).await?;
            if step.kind == Kind::Break {
                self.scopes.set_pipe(scope, one_of(&unnamed, has_unnamed));
                return Ok(true);
            }
            let named = self.named(step, scope).await?;
            let value = self
                .command(step, named, unnamed, has_unnamed, scope)
                .await
                .map_err(|failure| failure.located(|| self.spot(step)))?;
            self.scopes.set_pipe(scope, value);
        }
        if let Some(stopped) = self.setting.abort.failure() {
            return Err(stopped);
        }
        self.check_timeout()?;
        Ok(false)
    }

    async fn command(
        &mut self,
        step: &parse::Command,
        named: Args,
        unnamed: Vec<Value>,
        has_unnamed: bool,
        scope: ScopeId,
    ) -> Result<Value, Error> {
        let name = name_of(step);
        let found = self
            .setting
            .registry
            .look_up(name)
            .ok_or_else(|| Error::refused(format!("unknown command \"/{name}\"")))?;
        let mut call = Call {
            name: name.to_owned(),
            named,
            unnamed,
            has_unnamed,
            flags: step.flags,
            scope,
            run: self,
        };
        match found.act {
            Act::Now(answer) => answer(&mut call),
            Act::Later(answer) => answer(&mut call).await,
        }
    }

    /// The command's unnamed argument, and whether it was given one.
    ///
    /// A command with no unnamed argument of its own is handed the pipe
    /// instead, unless it is the first command of its closure or a `||` kept
    /// the pipe from it (`SlashCommandClosure.js#substituteUnnamedArgument`).
    async fn unnamed(
        &mut self,
        step: &parse::Command,
        shape: Shape,
        scope: ScopeId,
        first: bool,
    ) -> Result<(Vec<Value>, bool), Error> {
        if step.unnamed.is_empty() {
            if first || !step.inject_pipe {
                return Ok((Vec::new(), false));
            }
            return Ok((vec![self.scopes.pipe(scope)], true));
        }
        let mut parts = Vec::new();
        for part in &step.unnamed {
            parts.extend(self.resolve(part, scope).await?);
        }
        if !splits(shape) {
            parts = collapsed(parts);
        }
        Ok((parts, true))
    }

    async fn named(&mut self, step: &parse::Command, scope: ScopeId) -> Result<Args, Error> {
        let mut given = Vec::new();
        for argument in &step.named {
            let value = self.argument(argument, scope).await?;
            given.push((argument.name.clone(), value));
        }
        Ok(Args::new(given))
    }

    /// One `key=value` argument's value: the last part when substituting left
    /// several, which is what SillyTavern's `assign` leaves in place for an
    /// argument that takes one value.
    async fn argument(&mut self, argument: &NamedArg, scope: ScopeId) -> Result<Value, Error> {
        let Some(value) = &argument.value else {
            return Ok(Value::default());
        };
        let parts = self.resolve(value, scope).await?;
        Ok(parts.into_iter().next_back().unwrap_or_default())
    }

    /// One argument value: a closure as a value, a closure written `()` as its
    /// own pipe, and text with its macros substituted, which may leave several
    /// parts when a macro answered a closure.
    async fn resolve(&mut self, value: &parse::Value, scope: ScopeId) -> Result<Vec<Value>, Error> {
        match value {
            parse::Value::Closure(closure) => {
                let held = Arc::clone(closure);
                if !closure.execute_now {
                    return Ok(vec![Value::Closure(held)]);
                }
                let finished = self.call(held, Some(scope), Vec::new(), Vec::new()).await?;
                Ok(vec![finished.pipe])
            }
            parse::Value::Text { text, .. } => Ok(self.substitute(text, scope)),
        }
    }

    fn shape_of(&self, step: &parse::Command) -> Shape {
        self.setting
            .registry
            .shape(name_of(step))
            .unwrap_or(Shape::WHOLE)
    }

    fn spot(&self, step: &parse::Command) -> Spot {
        let (line, column) = error::place(&self.source, step.span.start);
        Spot {
            command: name_of(step).to_owned(),
            line,
            column,
        }
    }
}

/// The command a step calls: the `/:label` shorthand calls `/run`.
fn name_of(step: &parse::Command) -> &str {
    match step.kind {
        Kind::Run => "run",
        _ => &step.name,
    }
}

fn splits(shape: Shape) -> bool {
    shape.takes_unnamed && shape.split_unnamed
}

/// What `/break` leaves in the pipe: the value it was given, which is the
/// empty string when it was given none.
fn one_of(parts: &[Value], has_unnamed: bool) -> Value {
    if !has_unnamed {
        return Value::default();
    }
    parts.first().cloned().unwrap_or_default()
}

/// The parts of an unnamed argument a command takes whole: one value when it
/// is one, the parts joined when none of them is a closure, and the parts as
/// they are when one is, because a closure cannot be spliced into a string.
fn collapsed(parts: Vec<Value>) -> Vec<Value> {
    if parts.len() <= 1 {
        return parts;
    }
    if parts.iter().any(|part| part.as_closure().is_some()) {
        return parts;
    }
    vec![Value::Text(parts.iter().map(Value::text).collect())]
}
