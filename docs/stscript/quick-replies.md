# Quick Replies

A Quick Reply is a button that runs a script. A set of them is a file, a user
can attach several sets at once, and a Quick Reply can also run with no button
press at all, on one of eight triggers. The buttons are the visible part and
the triggers are the part that changes what a chat does, so both matter.

## Where they live

A set is one JSON file in the data folder, `QuickReplies/<name>.json`
(`src/constants.js:40`). SillyTavern saves one through
`POST /api/quick-replies/save` and deletes one through
`/api/quick-replies/delete`
(`public/scripts/extensions/quick-reply/src/QuickReplySet.js:377`), and it sends
every set in the folder with the settings
(`src/endpoints/settings.js:261`). taverne needs the same folder, a store beside
the presets store, and the same read on startup.

Which sets are active is settings, not file content.
`extension_settings.quickReplyV2` in `settings.json` holds the switches and
three lists of set links
(`public/scripts/extensions/quick-reply/src/QuickReplySettings.js:18`).

| Field | What it holds |
| --- | --- |
| `isEnabled` | Whether Quick Replies run at all, buttons and triggers alike. |
| `isCombined` | Whether the sets share one row of buttons. |
| `isPopout` | Whether the bar floats. |
| `config` | The sets active everywhere. |
| `chatConfig` | The sets this chat adds. |
| `charConfig` | The sets this character adds. |

The three lists are read in that order, and a trigger collects matches from all
three
(`public/scripts/extensions/quick-reply/src/AutoExecuteHandler.js:40`). `/qr-set` and its `on` and `off` forms
edit `config`. `/qr-chat-set` and its forms edit `chatConfig`, which means the
chat's list belongs in chat metadata.

## What one Quick Reply holds

The fields are on `QuickReply`
(`public/scripts/extensions/quick-reply/src/QuickReply.js:30`).

| Field | What it does |
| --- | --- |
| `id`, `label`, `title`, `icon`, `showLabel` | The button. `label` also names the Quick Reply for `/qr` and `/qr-update`. |
| `message` | The script. |
| `contextList` | Sets linked into this button's context menu. |
| `isHidden` | Keeps the button off the bar while leaving the Quick Reply callable. |
| `preventAutoExecute` | Stops triggers firing while this one runs. |
| `executeOnStartup`, `executeOnUser`, `executeOnAi`, `executeOnChatChange`, `executeOnGroupMemberDraft`, `executeOnNewChat`, `executeBeforeGeneration` | The seven boolean triggers. |
| `automationId` | The eighth trigger, matched against a world info entry's `automationId`. |

## The eight triggers

`AutoExecuteHandler` has one method per trigger, and each checks `isEnabled`
and the prevention stack before it runs anything
(`AutoExecuteHandler.js:16`).

| Trigger | Field | Where taverne fires it |
| --- | --- | --- |
| Startup | `executeOnStartup` | The first chat any client opens, in `chats/script/opened.rs`. |
| User message | `executeOnUser` | `chats/reply/mod.rs::save_user`, the one place every reply route saves the user's message. |
| AI message | `executeOnAi` | `chats/reply/run/mod.rs::run`, once the reply is in the chat. |
| Chat change | `executeOnChatChange` | `chats/script/opened.rs`, the route a client reports an open chat with. |
| Group member draft | `executeOnGroupMemberDraft` | `chats/reply/group/mod.rs::answer`, once the round has named the speaker. |
| New chat | `executeOnNewChat` | `chats/files/mod.rs::create` and `characters/groups/chats.rs::create`. |
| Before generation | `executeBeforeGeneration` | The top of the reply route, and of a group's `answer`, before the prompt is built. |
| World info automation | `automationId` | The reply route, over the ids `Turn::automations` carries (`AutoExecuteHandler.js:85`). |

Startup runs on the first chat a client opens rather than when the process
starts: a script's commands work on a chat, and a server holds no open chat of
its own. The same route carries the chat change, so a client reports both with
one call, `POST /characters/{card}/chats/{chat}/opened`, which answers the
quick replies that ran as `Set.Label`. A group chat has no such route, as the
chat routes a script runs in are a card's.

The world info ids are collected while the prompt is built, in
`chats/reply/lore/mod.rs::automations`, and fired by the route rather than by the
builder, so the dry run behind `/reply/prompt` previews a prompt and runs
nothing. `executeBeforeGeneration` runs before the chat is read for the
prompt, so what it writes is in that prompt; a script of its own that writes
to the chat moves the revision on, and the send that carries a stale one is
refused with a conflict.

Six of the eight are server events already. A message landing, a chat being
created, a reply starting and a world info entry activating all happen inside
the server, next to the chats store, the reply route and
[the activation pass](../../src/prompt/world_info/activation/mod.rs). Startup is
the server starting. Only chat change is a client event, and the frontend
reports it from the quick reply bar, which sends the chat it shows once per
card and chat.

That is the strongest argument for putting the runtime in the server. If the
runtime lived in the browser, `executeBeforeGeneration` could not run before the
prompt is built, and `executeOnAi` would fire only in whichever tab happened to
be open.

## Running one

`QuickReply.execute` makes a fresh scope, puts each argument into it as a macro
named `arg::<key>`, adds an empty `arg::*`, and runs the script
(`public/scripts/extensions/quick-reply/src/QuickReply.js:1878`). So
`/qr label=greet name=Ada` makes `{{arg::name}}` read `Ada` inside that script
and nowhere else.

While a Quick Reply runs, its `preventAutoExecute` is pushed on a stack and
popped afterwards (`AutoExecuteHandler.js:23`). A trigger that fires while the
top of the stack is set does nothing. taverne needs the same stack, per chat,
alongside serializing runs.

Arguments reach a Quick Reply three ways. `/qr` passes them, `/run` passes them
to a Quick Reply by name, and `/import` copies closures out of another Quick
Reply into the current scope, which is how a set ships a library of functions.

A trigger's run has no client watching it: its output is dropped, a command
that would ask the client for something reads the empty string at once rather
than waiting for an answer that cannot come, and a run that fails is logged
and leaves the next one to run, as `performAutoExecute` does with its `catch`.

Two things a browser does that a server cannot, which the commands and the
triggers alike settle this way:

- A Quick Reply whose `message` is no script, or whose set carries
  `disableSend`, goes into the chat input box in SillyTavern. The input box is
  the client's, so a trigger skips such a Quick Reply and `/qr` and `/run`
  refuse one.
- A set or a Quick Reply a command does not find leaves SillyTavern showing a
  toast and the command answering the empty string, which is what a command
  answers here. An argument SillyTavern's parser refuses before the command
  runs still refuses the run.

Three deviations the commands make on purpose. `/qr` also takes a label or a
`Set.Label`, because a client knows the button it drew by its label while the
number the lists' order gives it moves as the lists change. `/qr-update`
leaves `automationId` alone where the call left it out, rather than wiping it
as `updateQuickReply` does. `/qr-set-create` and `/qr-set-update` keep the
`name=` SillyTavern reads although it declares no such argument.

## What the frontend owns

The bar, the editor and the context menus. The bar draws the buttons of every
active set in order, honours `isCombined` and `isHidden`, and sends a press to
the server as a `/qr` run. The editor edits a set file through the store's
routes, and shows a script with the same autocomplete as the command input.

Keep the editor's debugger out of scope. SillyTavern's `/breakpoint` only works
inside its own editor, and that is the one command the inventory marks `skip`
for a reason other than a missing taverne feature.
