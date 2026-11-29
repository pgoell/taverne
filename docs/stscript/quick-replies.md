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

| Trigger | Field | When taverne fires it |
| --- | --- | --- |
| Startup | `executeOnStartup` | Once, when the server has read the data folder. |
| User message | `executeOnUser` | After a user message is in the chat. |
| AI message | `executeOnAi` | After a reply is in the chat. |
| Chat change | `executeOnChatChange` | When the open chat changes. |
| Group member draft | `executeOnGroupMemberDraft` | When a group reply has picked its speaker and before its turn is built. |
| New chat | `executeOnNewChat` | When a chat is created. |
| Before generation | `executeBeforeGeneration` | Before a prompt is built, so the script can still change it. |
| World info automation | `automationId` | When an activated entry carries a matching `automationId` (`AutoExecuteHandler.js:85`). |

Six of the eight are server events already. A message landing, a chat being
created, a reply starting and a world info entry activating all happen inside
the server, next to the chats store, the reply route and
[the activation pass](../../src/prompt/world_info/activation/mod.rs). Startup is
the server starting. Only chat change is a client event, and the frontend
reports it with the same call it uses to open a chat.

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

## What the frontend owns

The bar, the editor and the context menus. The bar draws the buttons of every
active set in order, honours `isCombined` and `isHidden`, and sends a press to
the server as a `/qr` run. The editor edits a set file through the store's
routes, and shows a script with the same autocomplete as the command input.

Keep the editor's debugger out of scope. SillyTavern's `/breakpoint` only works
inside its own editor, and that is the one command the inventory marks `skip`
for a reason other than a missing taverne feature.
