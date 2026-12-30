# STScript and Quick Replies

SillyTavern's STScript is the scripting language behind its slash commands and
its Quick Reply buttons. A card author writes `/setvar key=mood warm`, a user
types `/gen Describe the room`, and a Quick Reply set ships a whole program
that runs when a chat loads. taverne reads and writes SillyTavern's data, so it
has to run the scripts that data carries.

This folder is the design for that. It covers what the runtime is, where each
command runs, and in what order to build it.

- [The runtime](runtime.md). The parser, the closure tree, scopes, pipes,
  macro substitution, and the commands the runtime answers by itself.
- [Quick Replies](quick-replies.md). The set files, the settings, and the eight
  triggers that run a script without anybody typing.
- [Commands on the chat](commands/server-chat.md). Messages, swipes, variables,
  generation, the prompt, and the chat itself.
- [Commands on the stores](commands/server-data.md). Characters, groups, personas, world
  info, settings, and Quick Reply data.
- [Commands the client runs](commands/client.md). Popups, toasts, panels, the input box,
  and how a command that needs an answer gets one.
- [Commands left out](commands/not-yet.md). What is not built yet, and what taverne
  will not have.

## Where the runtime lives

The runtime belongs in the server, in Rust, beside the macro engine. Three
things decide that.

The scripts come from server data. A Quick Reply set is a file in the data
folder, a card's regex scripts and a preset's prompts travel with the card and
the preset, and `extension_settings.quickReplyV2` sits in `settings.json`. The
process that reads those files should be the one that runs them.

Most commands act on server state. Of the 293 commands SillyTavern 1.19.0
registers, 169 read or write a chat, a store or the settings, and 43 more need
nothing but the runtime itself. Running those 169 from a browser would mean one
HTTP call per command, with no way to keep a `/while` loop consistent.

The variables are already there. `/setvar` writes `chat_metadata.variables` and
`/setglobalvar` writes `extension_settings.variables.global`, the same two
stores the macro engine writes through
[`Variables`](../../src/prompt/macros/context/variables.rs). `{{getvar::mood}}`
in a card and `/getvar mood` in a script have to see the same value, so they
have to share the store.

The frontend keeps the 34 commands that need a browser. The server sends those
as effects over the run stream and waits for an answer when the command returns
one. [Commands the client runs](commands/client.md) has the protocol.

## The five groups

Every command sits in exactly one group.

| Group | Count | What it means |
| --- | --- | --- |
| `server` | 169 | taverne's server runs it. It reads or writes a chat, a message, a variable, a store, the settings, or it generates. |
| `language` | 43 | The runtime answers it alone. Grammar, flow, scope variables, and the arithmetic, string and list operations that touch nothing outside the runtime. |
| `client` | 34 | It needs the browser. A dialog, a toast, a panel, the input box, the clipboard, the theme, or navigation. |
| `later` | 31 | Worth having, but not built yet. Each row names what is missing. |
| `skip` | 16 | Left out. Each row says why. |

A pure operation such as `/add` or `/substr` could run anywhere, so `language`
is the useful place for it. Those commands need no store, no provider and no
browser, which means one issue can ship all 43 of them before any of the rest
works.

## Keeping the inventory honest

[`commands/inventory`](commands/inventory) reads a
SillyTavern checkout and prints every command it registers. SillyTavern
registers each one as
`SlashCommandParser.addCommandObject(SlashCommand.fromProps({ name: ... }))`, so
the script brace-matches that object and reads the keys at its top level.

```sh
docs/stscript/commands/inventory ~/src/SillyTavern --format=count   # 293
docs/stscript/commands/inventory ~/src/SillyTavern --format=names
```

To check the tables in this folder against a checkout, compare the two sets of
names. The command prints nothing when they agree.

```sh
diff <(docs/stscript/commands/inventory ~/src/SillyTavern --format=names) \
     <(grep -ho '^| `/[^`]*`' docs/stscript/*.md docs/stscript/commands/*.md | sed 's/^| `\///;s/`$//' | sort -u)
```

A command may appear in more than one table, so the doc side is a set.
`/input` has a row in the inventory and another in the list of commands that
return a value.

Two names in the tables are not registered commands. `//` is the comment the
parser drops, and the parser also accepts `/:name` as a shorthand for
`/run name` (`public/scripts/slash-commands/SlashCommandParser.js:934`), which
is grammar rather than a command and so has no row of its own.

## Build order

Seven issues, each one shippable and testable on its own. The original plan put
every store command in one issue. The inventory argues against that, because
that issue would carry 116 commands, so the stores split in two.

The order follows what each step needs. The runtime first, because nothing runs
without it. Chat and variables next, because they are what a script mostly
touches and they need no new provider work. Generation after that, since those
commands are the slow, streaming ones. The stores follow. Client effects come
sixth, because by then there is enough to drive from a real script. Quick
Replies come last, since a Quick Reply is a script plus a trigger plus a button,
and all three need everything before it.

### 1. The runtime, the language commands, and the run route

The parser, the closure tree, the scope chain, pipes, macro substitution, and
all 43 `language` commands. A route that runs a script and streams its result.

**Done when** `POST /api/.../script` runs
`/let x 2 | /mul {{var::x}} 3 | /if left={{pipe}} rule=eq right=6 {: /pass yes :}`
and the stream ends with `yes`, `/abort` ends a run with its message, `/break`
leaves a `/while` loop, and a parse error names its line and column.

### 2. Chat and message commands, and the variables

The 36 commands that read and write a chat, its messages, its swipes, its
variables and its metadata. Both variable stores go through the same
[`Variables`](../../src/prompt/macros/context/variables.rs) the macro engine
uses.

**Done when** `/send`, `/sys`, `/sendas`, `/hide`, `/cut` and `/messages` change
a chat file the way SillyTavern changes it, `/setvar` then `{{getvar::name}}` in
the next prompt reads the value the script wrote, and a test shows
`chat_metadata.variables` and `extension_settings.variables.global` holding what
SillyTavern would hold.

### 3. Generation commands

The 17 commands that ask the model or run a built-in extension. `/gen`,
`/genraw`, `/ask`, `/sysgen`, `/trigger`, `/continue`, `/impersonate`, `/regenerate`, `/stop`,
`/profile-genstream`, `/imagine`, `/summarize`, `/translate`, `/caption`,
`/expression-classify`, `/expression-list` and `/expression-fallback`.

**Done when** `/gen` returns text down the pipe, `/trigger` adds a reply to the
chat, `/stop` ends a generation under way and keeps what arrived, and a script
that runs `/trigger await=true | /echo done` reaches `/echo` only after the
reply is in the chat.

### 4. Characters, tags, groups, personas and world info

The 39 commands over those five stores.

**Done when** a script creates a character, tags it, adds it to a group, sets
the chat's persona, and writes a world info entry, and each change is in the
file on disk and on the change feed.

### 5. Prompt settings, connection, regex, reasoning, tools, data bank and vectors

The remaining 57 store and settings commands.

**Done when** `/instruct`, `/sysprompt`, `/context` and `/preset` select the
templates the next prompt is built from, `/regex` runs a named script over a
text, `/tools-register` adds a tool whose action is a closure and the model can
call it, and `/db-add` then `/db-search` finds the text that was added.

### 6. Client effects and the command input

The round-trip for the 34 `client` commands, and a command input in the
frontend with autocomplete over command names, named arguments and variables.

**Done when** `/input` in a script opens a dialog, and the value the user types
arrives down the pipe, `/echo` shows a toast, `/popup` and `/buttons` return
what the user pressed, closing the tab mid-script ends the run instead of
hanging it, and the input box completes `/sen` to `/send` and offers `name=` for
`/sendas`.

### 7. Quick Replies

The 20 Quick Reply data commands, the set files in `QuickReplies/`, the bar and
the editor in the frontend, and the eight auto-exec triggers.

**Done when** a set SillyTavern wrote loads and its buttons appear in the order
the file gives, pressing one runs its script, a Quick Reply marked
`executeOnChatChange` runs when the chat changes and one marked
`preventAutoExecute` does not run from inside another, a world info entry with
an `automationId` runs the matching Quick Reply when it activates, and the file
SillyTavern reads back is unchanged except for what was edited.
