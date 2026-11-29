# Commands the client runs

These 34 commands need a browser. Some of them only do something, such as
`/echo` showing a toast. Others have to come back with an answer, because
`/input` returns what the user typed and the next command in the pipe is
waiting for it.

The runtime stays in the server for both. The server sends an effect and, when
the command returns a value, waits for the client to answer.

## The round-trip

taverne already streams a reply as `text/event-stream` with named events, and
already has a change feed that a client resumes with `Last-Event-ID`
(`/api/events`). The script run route follows the same shape.

1. The client starts a run with a POST and reads the response stream.
2. The server streams `progress` events as steps finish, and a `done` event
   with the final pipe value.
3. When a step is a client command, the server streams an `effect` event. It
   carries an id, the command name, and the command's arguments already
   substituted.
4. An effect that returns nothing is fire and forget. The runtime goes on to
   the next step without waiting.
5. An effect that returns a value suspends the run. The client does the thing
   and POSTs the answer back, naming the effect id. The runtime takes the answer
   as the step's return value and continues.

Three rules keep it from hanging.

The run is tied to its stream. The client that started the run is the client
that answers its effects. If that stream ends, the run aborts, the same way
`DELETE .../reply` already stops a generation and keeps what arrived.

Every waiting effect has a deadline. A dialog the user never answers is a real
case, not a bug, so the runtime needs a bound. On a timeout the run aborts and
says which effect it was waiting on.

An answer names its effect. A late answer to an effect the run has moved past
is dropped, not applied to the wrong step.

## Which effects the run has to wait for

Nine of the 34 return something only the browser can produce, so those are the
effects that suspend a run. Four of them ask the user, and those four are what
makes a Quick Reply interactive, so build them first.

| Command | What it returns |
| --- | --- |
| `/input` | The text the user typed, or nothing when cancelled. |
| `/buttons` | The label of the button pressed, or an array of labels. |
| `/popup` | The popup's text result. |
| `/pick-icon` | The icon chosen, or `false` when cancelled. |
| `/clipboard-get` | The clipboard text. |
| `/is-mobile` | Whether the device is a mobile device. |
| `/loader-show` | A handle, which `/loader-hide` and `/loader-stop` then name. |
| `/loader-hide` | Whether an overlay was hidden. |
| `/loader-stop` | Whether an overlay was stopped. |

The handle is the client's. It hands one out, keeps the mapping, and the server
only passes it back through.

Other commands in this group also return a value, and none of them has to wait.
`/echo` returns its own text, `/beep` an empty string, `/go` and the two
checkpoint commands the name they moved to, `/del` the text of the messages it
deleted, and `/loader-wrap` the result of the closure it wrapped. The runtime
already knows all of those, so it sends the effect and goes on.

## The return argument is also a client boundary

Many `server` commands take a `return=` argument that chooses what happens to
the value they computed. The targets are `pipe`, `object`, `chat-html`,
`chat-text`, `popup-html`, `popup-text`, `toast-html`, `toast-text`, `console`
and `none` (`public/scripts/slash-commands/SlashCommandReturnHelper.js:8`).

So `/listvar` is a server command with a client tail. The server reads both
variable stores, and `return=` decides whether the text goes down the pipe, into
a chat message, or into a popup. Build it as one thing. The command computes a
value, and a shared step turns the value into a pipe value, a chat message, or
a client effect. Do not special-case each command that offers `return=`.

`chat-html` and `chat-text` are not client effects. SillyTavern sends a system
message (`SlashCommandReturnHelper.js:63`), which is a chat write the server
does, and the client then draws it like any other message.

## The command input

The frontend also needs somewhere to type a command. SillyTavern completes
command names, named arguments, enum values for an argument, variable names and
macros, which is most of why its scripts are writable at all.

The server has the only complete picture, since it holds the command registry,
the variable stores and the Quick Reply labels. So serve the completions rather
than duplicating the registry in TypeScript. One route returns the registry as
data, with each command's named arguments, their types, and whether each one is
required. Variable and label completions come from the chat the input sits in.

## The commands

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/?` | `/help` | Opens the help for macros, formatting and commands. | Opens a help panel. |
| `/beep` | `/ding` | Plays the message sound. | Only the browser can play it. |
| `/bgcol` |  | Builds a theme from a background image's main colour. | Themes are frontend CSS. |
| `/buttons` |  | Shows labelled buttons and returns the one the user pressed. | Needs a dialog, and returns the user's choice. |
| `/chat-jump` | `/chat-scrollto`, `/floor-teleport` | Scrolls the chat to a message. | Scrolling is frontend state. |
| `/chat-manager` | `/chat-history`, `/manage-chats` | Opens the chat manager for this character or group. | Opens a panel. |
| `/chat-reload` |  | Loads the current chat again. | Reloads the frontend's view of the chat. |
| `/chat-render` |  | Renders more of the chat into the view. | Rendering is frontend state. |
| `/checkpoint-exit` |  | Leaves a checkpoint chat for its parent. | Changes which chat the frontend shows. |
| `/checkpoint-go` |  | Opens the chat a message's checkpoint points at. | Changes which chat the frontend shows. |
| `/clipboard-get` |  | Returns the text on the OS clipboard. | Only the browser can read the clipboard. |
| `/clipboard-set` |  | Puts a text on the OS clipboard. | Only the browser can write the clipboard. |
| `/closechat` |  | Closes the current chat. | Changes which chat the frontend shows. |
| `/css-var` |  | Sets a CSS variable on an element. | CSS belongs to the frontend. |
| `/db` | `/databank`, `/data-bank` | Opens the data bank. | Opens a panel. |
| `/del` | `/delete`, `/delmode` | Opens the chat's delete mode, deleting the last messages when given a count. | Its bare form is a frontend mode. Use /cut for the count form. |
| `/echo` |  | Shows a text as a toast. | A toast is frontend chrome. |
| `/go` | `/char` | Opens a chat with a character or group by name. | Changes which chat the frontend shows. |
| `/input` | `/prompt` | Asks the user for text and returns it. | Needs a dialog, and returns the user's text. |
| `/is-mobile` |  | Whether the device is a mobile device. | Only the browser knows the device. |
| `/loader-hide` |  | Hides a loading overlay by handle, or every one. | The overlay is frontend chrome. |
| `/loader-show` |  | Shows a loading overlay and returns a handle for it. | The overlay is frontend chrome. |
| `/loader-stop` |  | Fires an overlay's stop action, as pressing its button would. | The overlay's button is frontend chrome. |
| `/loader-wrap` |  | Runs a closure behind a loading overlay. | The runtime runs the closure, and the overlay is frontend chrome. |
| `/member-peek` | `/peek`, `/memberpeek`, `/peekmember` | Opens a group member's character view. | Opens a panel. |
| `/pick-icon` |  | Opens the icon picker and returns the chosen icon. | Needs a dialog, and returns the user's choice. |
| `/pm-render` |  | Draws the prompt manager again. | Redraws a panel. |
| `/popup` |  | Shows a popup and waits for the user to close it. | Needs a dialog, and returns what the user pressed. |
| `/reasoning-collapse` | `/collapse-reasoning` | Collapses a message's reasoning block. | It only closes the block in the view, and stores nothing. |
| `/reasoning-expand` | `/expand-reasoning` | Opens a message's reasoning block. | It only opens the block in the view, and stores nothing. |
| `/reasoning-toggle` | `/toggle-reasoning` | Opens a closed reasoning block, or closes an open one. | It only changes the block in the view, and stores nothing. |
| `/setinput` |  | Writes a text into the message input box. | The input box is frontend state. |
| `/show-gallery` | `/sg` | Opens the gallery. | Opens a panel. |
| `/theme` |  | Reads or sets the UI theme by name. | Themes are frontend CSS. |
