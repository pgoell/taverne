# The STScript runtime

A script is text. The parser turns it into a tree, and the runtime walks the
tree. This page is the shape of both, with the SillyTavern behaviour each part
has to match.

## The tree

SillyTavern parses a script into one root closure and nothing else.
`SlashCommandParser.parse` returns a `SlashCommandClosure` whose `executorList`
holds one `SlashCommandExecutor` per command
(`public/scripts/slash-commands/SlashCommandExecutor.js:7`). An executor carries
the command name, the command it resolved to, its named arguments, its unnamed
arguments, the parser flags that were in force, and the offsets it covered in
the source text. An argument's value is either text or another closure, so the
tree nests through arguments.

In Rust that is three types.

```rust
struct Closure {
	parameters: Vec<(String, Argument)>,
	steps: Vec<Step>,
	run_now: bool,
	source: Range<usize>,
}

struct Step {
	name: String,
	named: Vec<(String, Argument)>,
	unnamed: Vec<Argument>,
	inject_pipe: bool,
	flags: Flags,
	source: Range<usize>,
}

enum Argument {
	Text(String),
	Closure(Closure),
}
```

Keep the source range on both. SillyTavern reports a parse error with a line, a
column and the text around it (`slash-commands.js:7014`), the autocomplete
needs to know which command the caret sits in, and a run that fails deep in a
Quick Reply has to say where.

The command table is separate from the tree. SillyTavern looks a name up in
`SlashCommandParser.commands` while parsing, and refuses any name that starts
with `/`, `#`, `:`, `parser-flag` or `breakpoint`
(`public/scripts/slash-commands/SlashCommandParser.js:66`). taverne should hold
the same table as a registry keyed by name and alias, so one lookup resolves
both.

## Closures run when they are called

A closure in an argument is not run while the argument is built. It is passed
as a value, and the command decides whether to call it. That is what makes
`/if`, `/while` and `/times` work with ordinary argument passing rather than
special grammar.

```
/if left={{var::x}} rule=gt right=3 {: /echo big :} else={: /echo small :}
```

Both branches arrive as closures. `/if` calls one.

A closure can declare parameters with defaults, as in `{: x=1 /echo {{var::x}} :}`,
and a call supplies values for them. SillyTavern keeps the declarations and the
supplied values as two lists and binds them in that order
(`public/scripts/slash-commands/SlashCommandClosure.js:258`). The two are
substituted against different scopes. A default resolves against the closure's
own scope, and a supplied value against the caller's
(`SlashCommandClosure.js:296`). Get that backwards and `{: x={{var::x}} :}`
reads the wrong `x`.

Writing `()` after a closure makes it run immediately instead, which the parser
records as `executeNow`
(`public/scripts/slash-commands/SlashCommandParser.js:805`). Then the argument
is the closure's pipe value, not the closure.

`/:name` is a shorthand the parser rewrites into a `/run name` step
(`public/scripts/slash-commands/SlashCommandParser.js:934`). It is grammar, not
a registered command.

## Three kinds of variable

A script sees three stores, and they behave differently. Keeping them apart is
the one thing most worth getting right, because a card and a script have to
agree about two of them.

**Scope variables**, written with `/let` and `/var`, live in memory for the run.
Each closure gets a `SlashCommandScope` with a parent, and a read walks up the
chain until it finds the name or runs out and throws
(`public/scripts/slash-commands/SlashCommandScope.js:86`). A write walks up the
same way and throws if no scope holds the name
(`SlashCommandScope.js:59`). `/let` refuses a name the current scope already
holds, but shadowing a parent's name is allowed (`SlashCommandScope.js:56`).
They never reach disk.

**Chat variables**, written with `/setvar` and read with `/getvar`, are
`chat_metadata.variables` in the chat file
(`public/scripts/variables.js:22`).

**Global variables**, written with `/setglobalvar`, are
`extension_settings.variables.global` in `settings.json`
(`public/scripts/variables.js:84`).

taverne already holds the last two.
[`Variables`](../../src/prompt/macros/context/variables.rs) carries both maps,
reads and writes them the way JavaScript does, and the macro engine takes it by
mutable reference. The runtime should take the same value. One run borrows one
`Variables`, every `/setvar` and every `{{setvar}}` in a prompt built during
that run writes through it, and the caller saves the two maps back to the chat
file and `settings.json` when the run ends. A script and a card then cannot
disagree, and neither can see a half-written store.

The scope chain is the new part, and it is a plain tree of maps. It holds
closure values as well as text, since `/let f {: /echo hi :}` is legal and
`/run f` calls it.

Scopes also hold macros, not only variables. A Quick Reply's arguments arrive
as scope macros named `arg::<key>`
(`public/scripts/extensions/quick-reply/src/QuickReply.js:1884`), which is how
`{{arg::name}}` works inside a Quick Reply and nowhere else. `/qr-arg` sets one.

## The pipe

Commands in one closure are separated by `|`, and each command's return value
becomes the pipe (`SlashCommandClosure.js:438`). The next command reads it in
one of two ways.

`{{pipe}}` in any argument resolves to it. A command given no unnamed argument
at all takes the pipe as its unnamed argument instead, unless it is the first
command in the closure. SillyTavern controls that per command with
`injectPipe`, and sets `_hasUnnamedArgument` so a command can tell an injected
pipe from a real argument.

The pipe starts as an empty string (`SlashCommandClosure.js:309`), falls through
to the parent scope when a closure has not set one
(`SlashCommandScope.js:20`), and a value that is neither a string nor a closure
is written as JSON before it is handed on (`SlashCommandClosure.js:626`).

## How many unnamed arguments a command gets

A command declares whether its unnamed arguments stay separate. Without
`splitUnnamedArgument` the parts are joined into one string, and with it the
command gets a list (`SlashCommandClosure.js:586`). `/times` sets it with a
count of 1, which splits `3` off as the repeat count and leaves the rest as the
closure to run. So the registry has to carry that flag per command, and the
runtime has to honour it when it builds the call.

## Macros are substituted at execution, per argument

This is the part that is easy to get wrong. Macros in an argument are not
resolved while parsing. They are resolved each time the step runs, just before
the command is called, by `substituteParams` on that argument's text
(`SlashCommandClosure.js:544` for named arguments and
`SlashCommandClosure.js:582` for unnamed ones).

So the body of a loop sees a fresh value on every pass.

```
/setvar key=i 0 | /times 3 {: /incvar i | /echo {{getvar::i}} :}
```

The order inside one argument is fixed. `{{pipe}}` and `{{var::name}}` resolve
against the scope chain, a scope macro resolves from the scope's macro list,
and everything else goes to the ordinary macro engine
(`SlashCommandClosure.js:155`). In taverne that last step is
[`evaluate`](../../src/prompt/macros/engine/mod.rs), called with the run's
`Variables`.

One case is not a string. When a macro resolves to a closure, the argument
becomes a list of parts rather than concatenated text
(`SlashCommandClosure.js:185`), because a closure cannot be spliced into a
string. The `Argument` type has to allow that.

A closure in an argument is never substituted. Its text is substituted later,
when it runs, against its own scope.

## Parser flags

`/parser-flag` turns a flag on or off for the rest of the parse
(`public/scripts/slash-commands/SlashCommandParser.js:922`). There are two
(`SlashCommandParser.js:38`), and the defaults come from the user's settings
(`SlashCommandParser.js:711`).

`STRICT_ESCAPING` lets a backslash escape any delimiter, and lets a backslash
escape itself (`SlashCommandParser.js:149`). Without it the parser matches
delimiters loosely instead (`SlashCommandParser.js:584`). Either way, a `|`
inside `{{ }}` does not end a command (`SlashCommandParser.js:972`).

`REPLACE_GETVAR` rewrites every `{{getvar::x}}` and `{{getglobalvar::x}}` in an
argument, at parse time, into a `/let _PARSER_PIPE_<uuid>` step that captures
the value plus a reference to that name
(`SlashCommandParser.js:647`). The point is to stop the value being substituted
a second time, which matters when the value itself contains braces. taverne has
to reproduce the rewrite, not only the flag, because a script written with the
flag on depends on the extra step being there.

## Running it

The runtime is async. `/gen` waits on a provider, `/delay` waits on a timer, and
`/trigger await=true` waits for a reply to land in the chat. A run also needs
two signals, which SillyTavern keeps as separate controllers.

An abort ends the whole run. `/abort` sets it, and the result carries
`isAborted` and the reason (`SlashCommandClosure.js:470`). The route's client
going away has to abort too, the way `DELETE .../reply` already stops a
generation.

A break ends the closure around it. `/break` sets it, the executor loop stops
when it is set (`SlashCommandClosure.js:313`), and the result carries `isBreak`
so `/while` and `/times` can stop looping (`SlashCommandClosure.js:369`).

Two runs must not interleave over one chat. A Quick Reply trigger can fire while
a script is running, and `preventAutoExecute` exists precisely because
SillyTavern hit that
(`public/scripts/extensions/quick-reply/src/AutoExecuteHandler.js:23`). Serialize
runs per chat, and carry the same prevention flag.

## The language commands

These 43 need nothing but the runtime. No store, no provider, no browser, which
is why they can ship first.

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `//` | `/#` | Starts a comment that runs nothing. | The parser drops it, so nothing reaches a command. |
| `/abort` |  | Stops the whole script, with an optional message. | Flow control inside the runtime. |
| `/abs` |  | The absolute value of a number. | Pure arithmetic on its arguments. |
| `/add` |  | The sum of its arguments. | Pure arithmetic on its arguments. |
| `/array-unwrap` | `/list-unwrap` | Takes the first item out of a list. | Pure operation on its argument. |
| `/array-wrap` | `/list-wrap` | Wraps a value in a list unless it is one already. | Pure operation on its argument. |
| `/break` |  | Leaves the closure, or the loop around it, with a value. | Flow control inside the runtime. |
| `/closure-deserialize` |  | Reads a closure back from text. | Converts the runtime's own closure value. |
| `/closure-serialize` |  | Writes a closure as text, so a variable can hold it. | Converts the runtime's own closure value. |
| `/cos` |  | The cosine of a number. | Pure arithmetic on its arguments. |
| `/delay` | `/wait`, `/sleep` | Waits the given number of milliseconds. | The runtime's own timer. |
| `/div` |  | The quotient of two numbers. | Pure arithmetic on its arguments. |
| `/fuzzy` |  | The item of a list that matches a string most closely. | Pure operation on its argument. |
| `/if` |  | Runs one of two closures, by comparing two operands. | Flow control inside the runtime. |
| `/len` | `/length` | The length of a string, list or dictionary. | Pure operation on its argument. |
| `/let` |  | Declares a scope variable. | Scope variables live in the runtime's scope chain. |
| `/log` |  | The logarithm of a number. | Pure arithmetic on its arguments. |
| `/lower` | `/lowercase`, `/to-lower` | A string in lower case. | Pure operation on its argument. |
| `/match` |  | The groups a regular expression matches in a string. | Pure operation on its argument. |
| `/max` |  | The largest of its arguments. | Pure arithmetic on its arguments. |
| `/min` |  | The smallest of its arguments. | Pure arithmetic on its arguments. |
| `/mod` |  | The remainder of two numbers. | Pure arithmetic on its arguments. |
| `/mul` |  | The product of its arguments. | Pure arithmetic on its arguments. |
| `/parser-flag` |  | Turns a parser flag on or off for the rest of the closure. | It changes how the parser reads the text it is parsing. |
| `/pass` | `/return` | Returns its argument unchanged. | Moves a value down the pipe and touches nothing else. |
| `/pow` |  | One number raised to another. | Pure arithmetic on its arguments. |
| `/qr-arg` |  | Sets a fallback value for an {{arg::name}} macro of the running Quick Reply. | It writes a scope macro that the runtime resolves. |
| `/rand` |  | A random number in a range, or a random item of a list. | Needs only the runtime's own generator. |
| `/replace` | `/re` | A string with each match of a pattern replaced. | Pure operation on its argument. |
| `/round` |  | A number rounded to the nearest whole number. | Pure arithmetic on its arguments. |
| `/run` | `/call`, `/exec` | Runs a closure, a Quick Reply or a named scope variable holding a closure. | The call form of the runtime itself. |
| `/sin` |  | The sine of a number. | Pure arithmetic on its arguments. |
| `/sort` |  | A list or dictionary sorted ascending. | Pure operation on its argument. |
| `/sqrt` |  | The square root of a number. | Pure arithmetic on its arguments. |
| `/sub` |  | The difference of its arguments. | Pure arithmetic on its arguments. |
| `/substr` | `/substring` | A slice of a string, by start and end. | Pure operation on its argument. |
| `/test` |  | Whether a regular expression matches a string. | Pure operation on its argument. |
| `/times` |  | Runs a closure a fixed number of times. | Flow control inside the runtime. |
| `/trimend` |  | Cuts a string back to the end of its last full sentence. | Pure operation on its argument. |
| `/trimstart` |  | Cuts a string back to the start of its first full sentence. | Pure operation on its argument. |
| `/upper` | `/uppercase`, `/to-upper` | A string in upper case. | Pure operation on its argument. |
| `/var` |  | Reads or writes a scope variable. | Scope variables live in the runtime's scope chain. |
| `/while` |  | Runs a closure while a comparison holds. | Flow control inside the runtime. |
