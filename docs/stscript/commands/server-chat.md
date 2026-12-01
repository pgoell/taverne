# Commands on the chat

These 67 commands read and write the open chat. They are the heart of what a
script does, and almost all of them map onto a route taverne already has.
`/send` is `POST .../messages`, `/hide` is `PUT .../messages/{index}/hidden`,
`/addswipe` is `POST .../messages/{index}/swipes`, and `/branch-create` is
`POST .../messages/{index}/branches`.

Three things in this group need care.

**The variables are shared with the macro engine.** `/setvar` and `{{setvar}}`
write the same map. The runtime borrows one
[`Variables`](../../../src/prompt/macros/context/variables.rs) for the run and the
caller saves it afterwards, so a script and a prompt built during that run agree
about every value. The 13 variable commands are thin wrappers over the methods
that type already has.

**A message index is not stable.** SillyTavern's commands take an index, or a
range such as `0-10`, into the chat as it stands when the step runs. A script
that deletes and then edits has to resolve each index against the chat at that
moment, not against a copy taken when the run started.

**Generation commands are slow and streaming.** `/gen` and `/trigger` go
through the same provider path as a reply, so they stream, they can be stopped,
and `await=true` on `/trigger` means the step does not return until the reply
is in the chat. Everything else here returns at once.

## Messages

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/send` |  | Adds a user message to the chat without generating a reply. | Writes a chat message. |
| `/sendas` |  | Adds a message to the chat as a named character. | Writes a chat message. |
| `/sys` | `/nar` | Adds a narrator message to the chat. | Writes a chat message. |
| `/comment` |  | Adds a comment message, which the prompt leaves out. | Writes a chat message. |
| `/messages` | `/message` | Returns the text of a message or a range of messages. | Reads the chat file. |
| `/message-role` |  | Reads or sets a message's role. | Changes a stored message. |
| `/message-name` |  | Reads or sets a message's sender name. | Changes a stored message. |
| `/hide` |  | Hides a message from the prompt. | Sets the message's hidden flag. |
| `/unhide` |  | Puts a hidden message back in the prompt. | Clears the message's hidden flag. |
| `/cut` |  | Deletes a message or a range of messages. | Deletes stored messages. |
| `/delname` | `/cancel` | Deletes every message a given name sent. | Deletes stored messages. |
| `/sysname` |  | Reads or sets the name future narrator messages carry in this chat. | Chat metadata. |

## Swipes

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/addswipe` | `/swipeadd` | Adds a swipe to the last message. | Writes the message's swipe list. |
| `/delswipe` | `/swipedel` | Deletes a swipe from the last message. | Writes the message's swipe list. |
| `/swipe` |  | Moves the last message to another of its swipes, or generates a new one. | Sets the message's active swipe, and may generate. |

## Chat variables

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/setvar` | `/setchatvar` | Sets a chat variable. | Chat variables are chat_metadata.variables, which the server writes to the chat file. |
| `/getvar` | `/getchatvar` | Reads a chat variable. | Chat variables are chat_metadata.variables, which the server reads from the chat file. |
| `/addvar` | `/addchatvar` | Adds to a chat variable, appending to it when it holds a list. | Writes chat_metadata.variables. |
| `/incvar` | `/incchatvar` | Adds one to a chat variable. | Writes chat_metadata.variables. |
| `/decvar` | `/decchatvar` | Takes one off a chat variable. | Writes chat_metadata.variables. |
| `/flushvar` | `/flushchatvar` | Deletes a chat variable. | Writes chat_metadata.variables. |

## Global variables

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/setglobalvar` |  | Sets a global variable. | Global variables are extension_settings.variables.global in settings.json. |
| `/getglobalvar` |  | Reads a global variable. | Reads extension_settings.variables.global from settings.json. |
| `/addglobalvar` |  | Adds to a global variable. | Writes extension_settings.variables.global. |
| `/incglobalvar` |  | Adds one to a global variable. | Writes extension_settings.variables.global. |
| `/decglobalvar` |  | Takes one off a global variable. | Writes extension_settings.variables.global. |
| `/flushglobalvar` |  | Deletes a global variable. | Writes extension_settings.variables.global. |
| `/listvar` | `/listchatvar` | Lists the chat and global variables. | Reads both stores the server owns. |

## Generation

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/gen` |  | Generates text from a prompt, with the chat as context, and returns it. | Runs a generation. |
| `/genraw` |  | Generates text from a prompt with no chat context, and returns it. | Runs a generation. |
| `/ask` |  | Asks a named character a prompt and returns the answer. | Runs a generation. |
| `/sysgen` |  | Generates a narrator message from a prompt. | Runs a generation and writes a message. |
| `/trigger` |  | Starts a reply, optionally from a named group member. | Runs a generation. |
| `/continue` | `/cont` | Continues the last message. | Runs a generation. |
| `/impersonate` | `/imp` | Writes the user's next message with the model. | Runs a generation. |
| `/regenerate` | `/regen` | Generates the last message again. | Runs a generation. |
| `/stop` | `/generate-stop` | Stops the running generation. | The generation runs on the server. |
| `/profile-genstream` |  | Generates streamed text through a named connection profile. | Runs a generation. |
| `/imagine` | `/sd`, `/img`, `/image` | Draws a picture into the chat and returns its URL. | Runs a generation and writes a message. |

## What goes into the prompt

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/inject` |  | Adds a text to the prompt at a position and depth, under an id. | The server builds the prompt. |
| `/flushinject` | `/flushinjects` | Removes one script injection, or every one. | The server builds the prompt. |
| `/listinjects` |  | Lists the chat's script injections. | The server builds the prompt. |
| `/note` |  | Reads or sets the author's note for this chat. | The author's note is chat metadata the prompt builder reads. |
| `/note-depth` | `/depth` | Reads or sets how deep in the chat the author's note sits. | The author's note is chat metadata the prompt builder reads. |
| `/note-frequency` | `/freq`, `/note-freq` | Reads or sets how often the author's note is inserted. | The author's note is chat metadata the prompt builder reads. |
| `/note-position` | `/pos`, `/note-pos` | Reads or sets where the author's note is inserted. | The author's note is chat metadata the prompt builder reads. |
| `/note-role` |  | Reads or sets the role the author's note is inserted as. | The author's note is chat metadata the prompt builder reads. |

## Tokens

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/tokens` |  | Counts the tokens of a text. | The server owns the tokenizer. |
| `/tokenizer` |  | Reads or sets the tokenizer. | The server owns the tokenizer. |
| `/trimtokens` |  | Cuts a text to a token limit, from either end. | Needs the tokenizer. |
| `/count` |  | Counts the tokens of the current chat. | Needs the tokenizer and the chat. |

## The chat itself

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/getchatname` |  | Returns the current chat's file name. | Reads the chats store. |
| `/renamechat` |  | Renames the current chat. | Writes the chats store. |
| `/delchat` |  | Deletes the current chat. | Writes the chats store. |
| `/newchat` |  | Starts a new chat with the current character. | Creates a chat in the chats store. |
| `/random` |  | Starts a new chat with a random character, optionally one with a given tag. | Picks from the characters store and creates a chat. |
| `/forcesave` |  | Writes the current chat and the settings to disk. | Both files belong to the server. |
| `/reroll-pick` |  | Changes the seed the {{pick}} macro draws with in this chat. | The seed lives in chat metadata, beside the macro engine. |
| `/branch-create` |  | Branches the chat at a message into a new chat. | Writes the chats store. |
| `/checkpoint-create` |  | Creates a checkpoint at a message. | Writes the chats store. |
| `/checkpoint-get` |  | Returns the name of a message's checkpoint. | Reads the chats store. |
| `/checkpoint-list` |  | Lists the chat's checkpoints. | Reads the chats store. |
| `/checkpoint-parent` |  | Returns the parent chat of this checkpoint. | Reads the chats store. |

## Background

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/bg` | `/background` | Sets the chat's background image. | The background is chat metadata and a file in the data folder. |
| `/lockbg` | `/bglock` | Locks the current background to this chat. | The background is chat metadata. |
| `/unlockbg` | `/bgunlock` | Unlocks the chat's background. | The background is chat metadata. |
| `/autobg` | `/bgauto` | Picks a background for the chat by asking the model about the chat. | A quiet generation plus the background list, both server work. |
