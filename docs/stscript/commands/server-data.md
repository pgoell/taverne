# Commands on the stores

These 116 commands read and write the stores and the settings. Characters,
tags, groups, personas, world info, the prompt templates, the connection, the
regex scripts, the tool registry, the data bank, the vector index and the Quick
Reply data.

Most of them already have a route. `/char-update` is
`PATCH /api/characters/{card}`, `/tag-add` is `POST /api/tags/{id}/assign`,
`/persona-set` is `PUT .../chats/{chat}/persona`, `/world` is
`PUT /api/worlds/global`, and `/preset` is
`PUT /api/presets/chat-completion/active`. Where a command has no route yet, the
data it wants is still in a store taverne owns, which is why the whole group is
`server`.

Four notes.

**World info timed effects are chat state.** `/wi-set-timed-effect` writes a
sticky, cooldown or delay that
[the activation pass](../../../src/prompt/world_info/activation/timed.rs) reads on
the next prompt. The effect belongs to the chat, not to the book, so it goes in
chat metadata.

**`/tools-register` registers a closure.** The action is STScript, so the tool
and its implementation both live in the runtime. When the model calls that tool,
the runtime runs the closure and the answer goes back as the tool result. That
makes the tool registry part of the runtime's state for the chat, not a static
table.

**A regex script can come from three places.** `settings.json`, a card's
`extensions.regex_scripts`, or a preset's, which
[`script.rs`](../../../src/prompt/regex/script.rs) already models. `/regex-toggle`
has to say which one it changed, and a script from a card cannot be written back
into the settings.

**Keys are write-only.** `/secret-write`, `/secret-id`, `/secret-rename` and
`/secret-delete` all work, because taverne's key routes take a key and answer a
masked hint. `/secret-read` does not, and the inventory marks it `skip` for
that reason.

## Characters

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/char-create` |  | Creates a character card. | Writes the characters store. |
| `/char-update` |  | Changes fields of a character card. | Writes the characters store. |
| `/char-delete` |  | Deletes a character card, and optionally its chats. | Writes the characters store. |
| `/char-duplicate` | `/dupe` | Copies a character card. | Writes the characters store. |
| `/char-get` | `/char-data` | Reads one field, or every field, of a character card. | Reads the characters store. |
| `/char-find` | `/findchar` | Finds a character by name or tag and returns its avatar key. | Reads the characters store. |
| `/rename-char` |  | Renames the current character. | Writes the characters store. |

## Tags

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/tag-add` |  | Assigns a tag to a character. | Writes the tags store. |
| `/tag-remove` |  | Takes a tag off a character. | Writes the tags store. |
| `/tag-exists` |  | Whether a character carries a tag. | Reads the tags store. |
| `/tag-list` |  | Lists a character's tags. | Reads the tags store. |
| `/tag-import` |  | Imports the tags a card brings with it. | Writes the tags store. |

## Group members

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/member-add` | `/addmember`, `/memberadd` | Adds a character to the group. | Writes the group. |
| `/member-remove` | `/removemember`, `/memberremove` | Takes a character out of the group. | Writes the group. |
| `/member-enable` | `/enable`, `/enablemember`, `/memberenable` | Lets a group member be drafted for replies. | Writes the group. |
| `/member-disable` | `/disable`, `/disablemember`, `/memberdisable` | Stops a group member being drafted for replies. | Writes the group. |
| `/member-up` | `/upmember`, `/memberup` | Moves a group member up the list. | Writes the group. |
| `/member-down` | `/downmember`, `/memberdown` | Moves a group member down the list. | Writes the group. |
| `/member-get` | `/getmember`, `/memberget` | Returns a group member's name, index, id or avatar. | Reads the group. |
| `/member-count` | `/countmember`, `/membercount` | Returns how many members the group has. | Reads the group. |

## Personas

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/persona-create` |  | Creates a persona. | Writes the personas in settings.json. |
| `/persona-update` |  | Changes a persona's fields. | Writes the personas in settings.json. |
| `/persona-delete` |  | Deletes a persona. | Writes the personas in settings.json. |
| `/persona-duplicate` |  | Copies a persona. | Writes the personas in settings.json. |
| `/persona-get` | `/persona-data` | Reads one field, or every field, of a persona. | Reads the personas in settings.json. |
| `/persona-set` | `/persona`, `/name` | Selects the persona this chat speaks as. | Writes the chat's persona. |
| `/persona-lock` | `/lock`, `/bind` | Locks the persona to this chat, this character, or by default. | Writes the persona lock. |
| `/persona-sync` | `/sync` | Rewrites the sender name of the user's messages to the current persona. | Changes stored messages. |

## World info

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/world` |  | Turns a world info book on or off, or returns the active ones. | Reads and writes the worlds store. |
| `/getglobalbooks` | `/getgloballore`, `/getglobalwi` | Lists the global world info books. | Reads the worlds store. |
| `/getchatbook` | `/getchatlore`, `/getchatwi` | Returns the chat's own book, creating one if it has none. | Reads and writes the worlds store. |
| `/getcharbook` | `/getcharlore`, `/getcharwi` | Returns the character's bound book. | Reads the characters store. |
| `/getpersonabook` | `/getpersonalore`, `/getpersonawi` | Returns the persona's bound book. | Reads the personas in settings.json. |
| `/createentry` | `/createlore`, `/createwi` | Creates an entry in a book and returns its uid. | Writes the worlds store. |
| `/findentry` | `/findlore`, `/findwi` | Finds an entry in a book by a field and returns its uid. | Reads the worlds store. |
| `/getentryfield` | `/getlorefield`, `/getwifield` | Reads a field of an entry. | Reads the worlds store. |
| `/setentryfield` | `/setlorefield`, `/setwifield` | Writes a field of an entry. | Writes the worlds store. |
| `/wi-set-timed-effect` |  | Sets a sticky, cooldown or delay effect on an entry. | Timed effects live in chat metadata, beside the activation pass. |
| `/wi-get-timed-effect` |  | Reads an entry's timed effect state. | Timed effects live in chat metadata, beside the activation pass. |

## Regex scripts

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/regex` |  | Runs a named regex script over a text. | The server runs the regex scripts. |
| `/regex-state` |  | Whether a regex script is on. | Regex scripts live in settings.json, a card or a preset. |
| `/regex-toggle` |  | Turns a regex script on or off. | Regex scripts live in settings.json, a card or a preset. |
| `/regex-preset` |  | Selects a regex preset, or returns the current one. | Regex scripts live in settings.json, a card or a preset. |

## Reasoning

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/reasoning-get` | `/get-reasoning` | Returns a message's reasoning block. | Reads the stored message. |
| `/reasoning-set` | `/set-reasoning` | Sets a message's reasoning block. | Writes the stored message. |
| `/reasoning-parse` | `/parse-reasoning` | Splits a reasoning block out of a text, by the reasoning settings. | The server parses reasoning. |
| `/reasoning-format` | `/format-reasoning` | Joins reasoning and content into one string, by the reasoning settings. | The server formats reasoning. |
| `/reasoning-template` | `/reasoning-formatting`, `/reasoning-preset` | Selects a reasoning template by name, or returns the current one. | Reasoning templates feed the prompt builder. |

## Tools

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/tools-list` | `/tool-list` | Lists the registered tools, in OpenAI function format. | The tool registry sits in the prompt builder. |
| `/tools-register` | `/tool-register` | Registers a tool whose action is a closure. | The registry and the closure both live in the server runtime. |
| `/tools-unregister` | `/tool-unregister` | Takes a tool out of the registry. | The tool registry sits in the prompt builder. |
| `/tools-invoke` | `/tool-invoke` | Calls a registered tool with JSON parameters. | The tool registry sits in the prompt builder. |

## Prompt settings and templates

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/instruct` |  | Selects an instruct template by name, or returns the current one. | Instruct templates feed the prompt builder. |
| `/instruct-on` |  | Turns instruct mode on. | Instruct mode changes the prompt the server builds. |
| `/instruct-off` |  | Turns instruct mode off. | Instruct mode changes the prompt the server builds. |
| `/instruct-state` | `/instruct-toggle` | Reads or sets whether instruct mode is on. | Instruct mode changes the prompt the server builds. |
| `/context` |  | Selects a context template by name, or returns the current one. | Context templates feed the prompt builder. |
| `/sysprompt` | `/system-prompt` | Selects a system prompt by name, or returns the current one. | The system prompt feeds the prompt builder. |
| `/sysprompt-on` | `/sysprompt-enable` | Turns the system prompt on. | The system prompt feeds the prompt builder. |
| `/sysprompt-off` | `/sysprompt-disable` | Turns the system prompt off. | The system prompt feeds the prompt builder. |
| `/sysprompt-state` | `/sysprompt-toggle` | Reads or sets whether the system prompt is on. | The system prompt feeds the prompt builder. |
| `/start-reply-with` |  | Reads or sets the text every reply starts with. | The prompt builder adds it. |
| `/stop-strings` | `/stopping-strings`, `/custom-stopping-strings`, `/custom-stop-strings` | Reads or sets the custom stopping strings. | The server sends them with the request. |
| `/prompt-post-processing` | `/ppp` | Reads or sets how the chat completion request is post-processed. | The server builds the request. |
| `/getpromptentry` | `/getpromptentries` | Returns which prompt manager entries are on. | Prompt entries live in the chat completion preset. |
| `/setpromptentry` | `/setpromptentries` | Turns prompt manager entries on or off. | Prompt entries live in the chat completion preset. |

## Connection

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/api` |  | Switches which API the server generates through. | The server holds the connection settings. |
| `/api-url` | `/server` | Reads or sets the API server's URL. | The server holds the connection settings. |
| `/model` |  | Reads or sets the model for the current API. | The server holds the connection settings. |
| `/preset` |  | Selects a preset for the current API, or returns the current one. | Presets are files in the presets store. |
| `/profile` |  | Switches to a connection profile, or returns the current one. | Profiles live in settings.json. |
| `/profile-create` |  | Creates a connection profile from the current settings. | Profiles live in settings.json. |
| `/profile-update` |  | Updates the selected connection profile. | Profiles live in settings.json. |
| `/profile-get` |  | Returns a connection profile's details. | Profiles live in settings.json. |
| `/profile-list` |  | Lists the connection profile names. | Profiles live in settings.json. |
| `/secret-write` |  | Writes a provider key under an id, with a label. | Keys live in the server's key store. |
| `/secret-id` | `/secret-rotate` | Reads or sets which key of a provider is active. | Keys live in the server's key store. |
| `/secret-rename` |  | Renames a key by id. | Keys live in the server's key store. |
| `/secret-delete` |  | Deletes a key by id. | Keys live in the server's key store. |

## Data bank and vectors

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/db-list` | `/databank-list`, `/data-bank-list` | Lists the data bank attachments. | Attachments are files in the data folder. |
| `/db-get` | `/databank-get`, `/data-bank-get` | Returns an attachment's text. | Attachments are files in the data folder. |
| `/db-add` | `/databank-add`, `/data-bank-add` | Adds an attachment and returns its URL. | Attachments are files in the data folder. |
| `/db-update` | `/databank-update`, `/data-bank-update` | Replaces an attachment's content, keeping its name. | Attachments are files in the data folder. |
| `/db-delete` | `/databank-delete`, `/data-bank-delete` | Deletes an attachment. | Attachments are files in the data folder. |
| `/db-enable` | `/databank-enable`, `/data-bank-enable` | Turns an attachment on. | The disabled list lives in settings.json. |
| `/db-disable` | `/databank-disable`, `/data-bank-disable` | Turns an attachment off. | The disabled list lives in settings.json. |
| `/db-ingest` | `/databank-ingest`, `/data-bank-ingest` | Vectorizes every data bank attachment. | The vector index belongs to the server. |
| `/db-purge` | `/databank-purge`, `/data-bank-purge` | Drops the vector index of every data bank attachment. | The vector index belongs to the server. |
| `/db-search` | `/databank-search`, `/data-bank-search` | Searches the data bank by vector similarity and returns file URLs. | The vector index belongs to the server. |
| `/vector-query` |  | Reads or sets how many messages the vector query uses. | A vector setting in settings.json. |
| `/vector-threshold` |  | Reads or sets the vector score threshold. | A vector setting in settings.json. |
| `/vector-max-entries` |  | Reads or sets the world info vector entry limit. | A vector setting in settings.json. |
| `/vector-chats-state` |  | Reads or sets whether chats are vectorized. | A vector setting in settings.json. |
| `/vector-files-state` |  | Reads or sets whether files are vectorized. | A vector setting in settings.json. |
| `/vector-worldinfo-state` |  | Reads or sets whether world info is vectorized. | A vector setting in settings.json. |

## Gallery

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/list-gallery` | `/lg` | Lists the images in a character's or group's gallery. | The gallery is a folder in the data folder. |

## Quick reply data

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/qr` |  | Runs a Quick Reply by label, with arguments. | The runtime runs the script the Quick Reply holds. |
| `/qr-list` |  | Lists the Quick Replies of a set. | Quick Reply sets are files in the data folder. |
| `/qr-get` |  | Returns a Quick Reply's properties. | Quick Reply sets are files in the data folder. |
| `/qr-create` |  | Creates a Quick Reply in a set. | Quick Reply sets are files in the data folder. |
| `/qr-update` |  | Changes a Quick Reply. | Quick Reply sets are files in the data folder. |
| `/qr-delete` |  | Deletes a Quick Reply from a set. | Quick Reply sets are files in the data folder. |
| `/qr-set-list` |  | Lists the Quick Reply sets. | Quick Reply sets are files in the data folder. |
| `/qr-set-create` | `/qr-presetadd` | Creates a Quick Reply set, replacing one of the same name. | Quick Reply sets are files in the data folder. |
| `/qr-set-update` | `/qr-presetupdate` | Changes a Quick Reply set's settings. | Quick Reply sets are files in the data folder. |
| `/qr-set-delete` | `/qr-presetdelete` | Deletes a Quick Reply set. | Quick Reply sets are files in the data folder. |
| `/qr-set` |  | Turns a set on or off in the global Quick Reply list. | The global list lives in settings.json. |
| `/qr-set-on` |  | Adds a set to the global Quick Reply list. | The global list lives in settings.json. |
| `/qr-set-off` |  | Takes a set out of the global Quick Reply list. | The global list lives in settings.json. |
| `/qr-chat-set` |  | Turns a set on or off in this chat's Quick Reply list. | The chat's list lives in chat metadata. |
| `/qr-chat-set-on` |  | Adds a set to this chat's Quick Reply list. | The chat's list lives in chat metadata. |
| `/qr-chat-set-off` |  | Takes a set out of this chat's Quick Reply list. | The chat's list lives in chat metadata. |
| `/qr-contextadd` |  | Links a set to a Quick Reply's context menu. | Quick Reply sets are files in the data folder. |
| `/qr-contextdel` |  | Unlinks a set from a Quick Reply's context menu. | Quick Reply sets are files in the data folder. |
| `/qr-contextclear` |  | Clears a Quick Reply's context menu links. | Quick Reply sets are files in the data folder. |
| `/import` |  | Copies closures out of another Quick Reply into this scope. | Reads Quick Reply files and writes the runtime's scope. |
