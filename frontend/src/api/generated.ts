import * as Data from "effect/Data"
import * as Effect from "effect/Effect"
import type { SchemaError } from "effect/Schema"
import * as Schema from "effect/Schema"
import * as Stream from "effect/Stream"
import * as Sse from "effect/encoding/Sse"
import * as HttpClient from "effect/http/HttpClient"
import * as HttpClientError from "effect/http/HttpClientError"
import * as HttpClientRequest from "effect/http/HttpClientRequest"
import * as HttpClientResponse from "effect/http/HttpClientResponse"

export type Assistant_Speaker = "user" | "assistant"

export const Assistant_Speaker = Schema.Literals(["user", "assistant"]).annotate({ "description": "Who wrote a message of the conversation.", "identifier": "assistant.Speaker" })

export type Assistant_Said = { readonly "role": Assistant_Speaker, readonly "text": string }

export const Assistant_Said = Schema.Struct({ "role": Assistant_Speaker, "text": Schema.String }).annotate({ "description": "One message of the conversation so far.", "identifier": "assistant.Said" })

export type Assistant_Asked = { readonly "card"?: string | null, readonly "chat"?: string | null, readonly "group"?: string | null, readonly "messages": globalThis.ReadonlyArray<Assistant_Said>, readonly "model"?: string | null, readonly "world"?: string | null }

export const Assistant_Asked = Schema.Struct({ "card": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The card id of the character the user has open, which \"this\ncharacter\" means." })), "chat": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The chat name the user has open for `card` or `group`, which \"this\nchat\" means." })), "group": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The group id of the group chat the user has open, which \"this group\"\nmeans." })), "messages": Schema.Array(Assistant_Said).annotate({ "description": "The conversation, oldest first, ending in the user's message." }), "model": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The model to ask, over the one the chat replies with." })), "world": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The lorebook name the user has open, which \"this lorebook\" means." })) }).annotate({ "description": "What the assistant is asked.", "identifier": "assistant.Asked" })

export type Assistant_Field = { readonly "after": Schema.Json, readonly "before": Schema.Json, readonly "key": string } & { readonly [x: string]: Schema.Json }

export const Assistant_Field = Schema.StructWithRest(Schema.Struct({ "after": Schema.Json.annotate({ "expected": "JSON value" }), "before": Schema.Json.annotate({ "expected": "JSON value" }), "key": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One field a proposal changes: what it held when the assistant proposed the\nchange, and what it would hold.", "identifier": "assistant.Field" })

export type Assistant_Target = { readonly "area": "character", readonly "card"?: string | null } & { readonly [x: string]: Schema.Json } | { readonly "area": "lorebook_entry", readonly "lorebook": string, readonly "uid"?: number | null } & { readonly [x: string]: Schema.Json } | { readonly "area": "prompt", readonly "identifier"?: string | null, readonly "preset": string } & { readonly [x: string]: Schema.Json } | { readonly "area": "preset", readonly "preset": string } & { readonly [x: string]: Schema.Json } | { readonly "area": "regex", readonly "id"?: string | null } & { readonly [x: string]: Schema.Json } | { readonly "area": "quick_reply", readonly "id"?: number | null, readonly "set": string } & { readonly [x: string]: Schema.Json } | { readonly "area": "persona", readonly "avatar": string } & { readonly [x: string]: Schema.Json }

export const Assistant_Target = Schema.Union([Schema.StructWithRest(Schema.Struct({ "area": Schema.Literal("character"), "card": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A character's card, or a new character when `card` is left out." }), Schema.StructWithRest(Schema.Struct({ "area": Schema.Literal("lorebook_entry"), "lorebook": Schema.String, "uid": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "format": "int64" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "An entry of a lorebook, or a new entry when `uid` is left out." }), Schema.StructWithRest(Schema.Struct({ "area": Schema.Literal("prompt"), "identifier": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])), "preset": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A prompt of a chat completion preset, or a new prompt when\n`identifier` is left out." }), Schema.StructWithRest(Schema.Struct({ "area": Schema.Literal("preset"), "preset": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The samplers and lengths of a chat completion preset." }), Schema.StructWithRest(Schema.Struct({ "area": Schema.Literal("regex"), "id": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A global regex script, or a new one when `id` is left out." }), Schema.StructWithRest(Schema.Struct({ "area": Schema.Literal("quick_reply"), "id": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "format": "int64" })), "set": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A reply of a quick reply set, or a new reply when `id` is left out." }), Schema.StructWithRest(Schema.Struct({ "area": Schema.Literal("persona"), "avatar": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One of the user's personas." })], { mode: "oneOf" }).annotate({ "description": "What a proposal changes. Each area of the app the assistant writes is one\nvariant.", "identifier": "assistant.Target" })

export type Assistant_Streamed = { readonly "text": string, readonly "type": "text" } & { readonly [x: string]: Schema.Json } | { readonly "text": string, readonly "type": "reasoning" } & { readonly [x: string]: Schema.Json } | { readonly "error"?: string | null, readonly "name": string, readonly "shown": string, readonly "type": "tool" } & { readonly [x: string]: Schema.Json } | { readonly "fields": globalThis.ReadonlyArray<Assistant_Field>, readonly "id": string, readonly "summary": string, readonly "target": Assistant_Target, readonly "title": string, readonly "type": "proposal" } & { readonly [x: string]: Schema.Json } | { readonly "type": "done" } & { readonly [x: string]: Schema.Json } | { readonly "message": string, readonly "type": "error" } & { readonly [x: string]: Schema.Json }

export const Assistant_Streamed = Schema.Union([Schema.StructWithRest(Schema.Struct({ "text": Schema.String, "type": Schema.Literal("text") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A `text` event: the next piece of the assistant's answer." }), Schema.StructWithRest(Schema.Struct({ "text": Schema.String, "type": Schema.Literal("reasoning") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The model's reasoning, apart from its answer." }), Schema.StructWithRest(Schema.Struct({ "error": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "Why it failed, when it did. The model was told and may try again." })), "name": Schema.String, "shown": Schema.String.annotate({ "description": "What it did, for the user, such as \"Read Bea\"." }), "type": Schema.Literal("tool") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A `tool` event: a call the assistant made." }), Schema.StructWithRest(Schema.Struct({ "fields": Schema.Array(Assistant_Field), "id": Schema.String.annotate({ "description": "Unique to this proposal, so that the page can tell every proposal of a\nconversation apart: providers repeat tool-call ids across answers." }), "summary": Schema.String.annotate({ "description": "What the change does, in the assistant's words." }), "target": Assistant_Target, "title": Schema.String.annotate({ "description": "What the change is made to, such as the character's name." }), "type": Schema.Literal("proposal") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A `proposal` event: a change the assistant asks the user to look at.\nNothing is written until the user applies it." }), Schema.StructWithRest(Schema.Struct({ "type": Schema.Literal("done") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]), Schema.StructWithRest(Schema.Struct({ "message": Schema.String, "type": Schema.Literal("error") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The `error` event, which ends the stream." })], { mode: "oneOf" }).annotate({ "description": "One event of an answer. The stream ends with one `done` or one `error`.\nIts `type` is the event's name, so a client that reads only the data can\ntell one from another.", "identifier": "assistant.Streamed" })

export type Code = "bad_request" | "not_found" | "forbidden" | "conflict" | "payload_too_large" | "quota_exceeded" | "too_many_requests" | "internal" | "upstream"

export const Code = Schema.Literals(["bad_request", "not_found", "forbidden", "conflict", "payload_too_large", "quota_exceeded", "too_many_requests", "internal", "upstream"]).annotate({ "description": "What kind of failure an answer reports. A client branches on the code, and\nthe status of the answer follows from it.", "identifier": "Code" })

export type Error = { readonly "code": Code, readonly "message": string } & { readonly [x: string]: Schema.Json }

export const Error = Schema.StructWithRest(Schema.Struct({ "code": Code, "message": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Why a request failed. The code says what kind of failure it is, the message\nis for a person to read.", "identifier": "Error" })

export type Failure = { readonly "error": Error } & { readonly [x: string]: Schema.Json }

export const Failure = Schema.StructWithRest(Schema.Struct({ "error": Error }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The body of every failed answer, whatever the route and whatever went\nwrong: `{\"error\":{\"code\":\"not_found\",\"message\":\"...\"}}`.", "identifier": "Failure" })

export type Assistant_Chosen = { readonly "fields": globalThis.ReadonlyArray<Assistant_Field>, readonly "target": Assistant_Target }

export const Assistant_Chosen = Schema.Struct({ "fields": Schema.Array(Assistant_Field).annotate({ "description": "The fields to write, each with the `before` the proposal carried." }), "target": Assistant_Target }).annotate({ "description": "The part of a proposal the user keeps.", "identifier": "assistant.Chosen" })

export type Assistant_Applied = { readonly "target": string } & { readonly [x: string]: Schema.Json }

export const Assistant_Applied = Schema.StructWithRest(Schema.Struct({ "target": Schema.String.annotate({ "description": "What was written, such as the card id of the character, new or not." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "What applying wrote.", "identifier": "assistant.Applied" })

export type Assistant_Conversation = { readonly "revision": string, readonly "turns": globalThis.ReadonlyArray<Schema.Json> } & { readonly [x: string]: Schema.Json }

export const Assistant_Conversation = Schema.StructWithRest(Schema.Struct({ "revision": Schema.String.annotate({ "description": "What the next save names as `base`; empty before anything was saved." }), "turns": Schema.Array(Schema.Json.annotate({ "expected": "JSON value" })).annotate({ "description": "The turns as the page wrote them, oldest first. The server keeps\nthem as they are; empty before anything was saved." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The conversation as it was saved last.", "identifier": "assistant.Conversation" })

export type Assistant_Saved = { readonly "base": string, readonly "turns": globalThis.ReadonlyArray<Schema.Json> }

export const Assistant_Saved = Schema.Struct({ "base": Schema.String.annotate({ "description": "The revision the page read last, empty when it read none." }), "turns": Schema.Array(Schema.Json.annotate({ "expected": "JSON value" })) }).annotate({ "description": "A conversation to save over the one of revision `base`.", "identifier": "assistant.Saved" })

export type Backgrounds_Named = { readonly "name": string } & { readonly [x: string]: Schema.Json }

export const Backgrounds_Named = Schema.StructWithRest(Schema.Struct({ "name": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The file name a background is stored under.", "identifier": "backgrounds.Named" })

export type Caching_Settings = { readonly "cachingAtDepth": number, readonly "enableSystemPromptCache": boolean, readonly "extendedTTL": boolean, readonly "stabilizePrefix": boolean } & { readonly [x: string]: Schema.Json }

export const Caching_Settings = Schema.StructWithRest(Schema.Struct({ "cachingAtDepth": Schema.Number.annotate({ "description": "How many role changes from the end of history to place a breakpoint, or\n`-1` to disable the history breakpoint.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })), "enableSystemPromptCache": Schema.Boolean.annotate({ "description": "Whether the system prompt block carries a cache breakpoint." }), "extendedTTL": Schema.Boolean.annotate({ "description": "Whether to ask for an extended one-hour cache TTL where supported." }), "stabilizePrefix": Schema.Boolean.annotate({ "description": "Whether to keep the cached prompt prefix stable across turns by\nmoving dynamic lorebook entries and depth injections to the uncached\ntail, pinning pre-history macros for the cache TTL, and capping\nreasoning and prompt regex depth windows." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Prompt caching settings kept under `extension_settings.taverne.caching`.", "identifier": "caching.Settings" })

export type Caching_Change = { readonly "cachingAtDepth"?: number | null, readonly "enableSystemPromptCache"?: boolean | null, readonly "extendedTTL"?: boolean | null, readonly "stabilizePrefix"?: boolean | null }

export const Caching_Change = Schema.Struct({ "cachingAtDepth": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "format": "int64" })), "enableSystemPromptCache": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null])), "extendedTTL": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null])), "stabilizePrefix": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null])) }).annotate({ "description": "Partial update for prompt caching settings.", "identifier": "caching.Change" })

export type Caption_Asked = { readonly "card"?: string | null, readonly "prompt"?: string | null, readonly "url": string }

export const Caption_Asked = Schema.Struct({ "card": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The character the picture is sent to, whose card `{{char}}` and its\nsiblings in the template read. Left out, they resolve to nothing." })), "prompt": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "What to ask the model about the picture, instead of the settings'\n`prompt`. Its macros are resolved." })), "url": Schema.String.annotate({ "description": "The picture, at the URL its upload answered with, under\n`/user/images/`. A URL this server keeps no attachment at names\nnothing." }) }).annotate({ "description": "What the caption of a picture is asked for.", "identifier": "caption.Asked" })

export type Caption_Captioned = { readonly "caption": string, readonly "text": string } & { readonly [x: string]: Schema.Json }

export const Caption_Captioned = Schema.StructWithRest(Schema.Struct({ "caption": Schema.String.annotate({ "description": "What the model said the picture holds." }), "text": Schema.String.annotate({ "description": "The message to send with the picture: the settings' `template` with the\ncaption in it and its macros resolved." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A caption, and the message it goes into.", "identifier": "caption.Captioned" })

export type Caption_Settings = { readonly "auto_mode"?: boolean | null, readonly "multimodal_api"?: string | null, readonly "multimodal_model"?: string | null, readonly "prompt"?: string | null, readonly "prompt_ask"?: boolean | null, readonly "refine_mode"?: boolean | null, readonly "show_in_chat"?: boolean | null, readonly "source"?: string | null, readonly "template"?: string | null }

export const Caption_Settings = Schema.Struct({ "auto_mode": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether a picture is captioned as soon as it is attached." })), "multimodal_api": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "Which service the multimodal model is on, as SillyTavern names it.\ntaverne always asks the connected provider and reads this only to\nleave a SillyTavern setup as it was." })), "multimodal_model": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The connected provider's model that looks at the picture, as\n`PUT /api/connection` names the provider. It must take `image` input,\nwhich `GET /api/models` says of each." })), "prompt": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "What the model is asked about a picture." })), "prompt_ask": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether the prompt is asked for each time." })), "refine_mode": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether the message is put up for editing before it is sent." })), "show_in_chat": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether the picture is shown in the chat beside its caption." })), "source": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "Where the caption comes from. SillyTavern's `local`, `extras` and\n`horde` run a model in its own server, so taverne offers `multimodal`\nalone and reads this only to leave a SillyTavern setup as it was." })), "template": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The message the caption goes into, at `{{caption}}`." })) }).annotate({ "description": "The captioning settings, under the names SillyTavern's\n`extension_settings.caption` gives them. An answer carries every one; a\nchange carries only the ones it changes.", "identifier": "caption.Settings" })

export type Characters_Entry = { readonly "create_date"?: Schema.Json, readonly "fav": boolean, readonly "modified": number, readonly "name": string, readonly "size": number, readonly "stem": string, readonly "tag_ids": globalThis.ReadonlyArray<string>, readonly "tags": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Characters_Entry = Schema.StructWithRest(Schema.Struct({ "create_date": Schema.optionalKey(Schema.Json.annotate({ "expected": "JSON value", "description": "The card's `create_date`, in whichever form the card holds it: an ISO\ntime from a recent SillyTavern, other text or a number from older ones." })), "fav": Schema.Boolean.annotate({ "description": "Whether the card is a favourite." }), "modified": Schema.Number.annotate({ "description": "The PNG's last change, in milliseconds since the Unix epoch.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })), "name": Schema.String, "size": Schema.Number.annotate({ "description": "The PNG's length in bytes.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "stem": Schema.String.annotate({ "description": "The card's file name without `.png`, which names the character in\nevery other route." }), "tag_ids": Schema.Array(Schema.String).annotate({ "description": "The ids of the tags the settings give the character, which the tags\nroutes name." }), "tags": Schema.Array(Schema.String) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A character as the list shows it, read from the index rather than the PNG.", "identifier": "characters.Entry" })

export type Characters_Listed = { readonly "characters": globalThis.ReadonlyArray<Characters_Entry>, readonly "total": number } & { readonly [x: string]: Schema.Json }

export const Characters_Listed = Schema.StructWithRest(Schema.Struct({ "characters": Schema.Array(Characters_Entry), "total": Schema.Number.annotate({ "description": "How many characters match, on every page together." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One page of the characters that match.", "identifier": "characters.Listed" })

export type Characters_Shown = { readonly "card": { readonly [x: string]: Schema.Json }, readonly "stem": string } & { readonly [x: string]: Schema.Json }

export const Characters_Shown = Schema.StructWithRest(Schema.Struct({ "card": Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })).annotate({ "description": "The card as SillyTavern writes it: the V2 fields in `data`, their V1\ncopies at the top, and every key taverne does not know where the card\nheld it." }), "stem": Schema.String.annotate({ "description": "The card's file name without `.png`." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A character's card.", "identifier": "characters.Shown" })

export type Characters_Doomed = { readonly "characters": globalThis.ReadonlyArray<string>, readonly "chats"?: boolean } & { readonly [x: string]: Schema.Json }

export const Characters_Doomed = Schema.StructWithRest(Schema.Struct({ "characters": Schema.Array(Schema.String).annotate({ "description": "The stems of the cards." }), "chats": Schema.optionalKey(Schema.Boolean.annotate({ "description": "Deletes their chats folders too, else they stay." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Characters to delete together.", "identifier": "characters.Doomed" })

export type Characters_Linked = { readonly "url": string } & { readonly [x: string]: Schema.Json }

export const Characters_Linked = Schema.StructWithRest(Schema.Struct({ "url": Schema.String.annotate({ "description": "A character's page on Chub, Pygmalion, RisuRealm or AI Character Cards,\nor a PNG or JSON card on Discord's CDN, catbox or raw GitHub." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The page of a card site to import the character from.", "identifier": "characters.Linked" })

export type Chats_Backup = { readonly "name": string, readonly "size": number, readonly "stamp"?: string | null } & { readonly [x: string]: Schema.Json }

export const Chats_Backup = Schema.StructWithRest(Schema.Struct({ "name": Schema.String.annotate({ "description": "The backup's file name in `backups/`." }), "size": Schema.Number.annotate({ "description": "The file's length in bytes.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "stamp": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The `YYYYMMDD-HHMMSS` timestamp from the file name, when present." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One chat backup kept on disk for a character.", "identifier": "chats.Backup" })

export type Chats_Restored = { readonly "name"?: string | null } & { readonly [x: string]: Schema.Json }

export const Chats_Restored = Schema.StructWithRest(Schema.Struct({ "name": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The chat name to restore under; defaults to `<card> - Restored <timestamp>`." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Optional name for the restored chat.", "identifier": "chats.Restored" })

export type Chats_Named = { readonly "name": string, readonly "revision": string } & { readonly [x: string]: Schema.Json }

export const Chats_Named = Schema.StructWithRest(Schema.Struct({ "name": Schema.String, "revision": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A chat and the revision a change to it names.", "identifier": "chats.Named" })

export type Chats_Summary = { readonly "last_date": Schema.Json, readonly "last_message": string, readonly "messages": number, readonly "name": string, readonly "size": string } & { readonly [x: string]: Schema.Json }

export const Chats_Summary = Schema.StructWithRest(Schema.Struct({ "last_date": Schema.Json.annotate({ "expected": "JSON value", "description": "When the last message was sent, in whichever form the file holds it." }), "last_message": Schema.String.annotate({ "description": "The text of the last message." }), "messages": Schema.Number.annotate({ "description": "How many messages it holds." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "name": Schema.String.annotate({ "description": "The file name without `.jsonl`, which every other route names the\nchat by." }), "size": Schema.String.annotate({ "description": "The file's length, as SillyTavern formats it: `1.21KB`." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One chat, as a list shows it.", "identifier": "chats.Summary" })

export type Chats_Started = { readonly "greeting"?: number, readonly "name"?: string | null } & { readonly [x: string]: Schema.Json }

export const Chats_Started = Schema.StructWithRest(Schema.Struct({ "greeting": Schema.optionalKey(Schema.Number.annotate({ "description": "Which greeting opens the chat: 0 for the card's first message, then\nthe alternate greetings in order. An empty first message is not one." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))), "name": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The chat's file name without `.jsonl`, less what no file name can\nhold; SillyTavern's `<character> - <date>` when left out." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "How to start a chat.", "identifier": "chats.Started" })

export type Chats_Note = { readonly "depth": number, readonly "interval": number, readonly "position": number, readonly "prompt": string, readonly "role": number } & { readonly [x: string]: Schema.Json }

export const Chats_Note = Schema.StructWithRest(Schema.Struct({ "depth": Schema.Number.annotate({ "description": "`note_depth`: how many messages from the end it goes in at, for\nposition 1.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })), "interval": Schema.Number.annotate({ "description": "`note_interval`: the note goes in every this many messages the persona\nsends. Zero or less turns it off, and one puts it in every turn.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })), "position": Schema.Number.annotate({ "description": "`note_position`: 0 after the main prompt, 1 in the chat `depth`\nmessages from the end, 2 before the main prompt, -1 nowhere.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })), "prompt": Schema.String.annotate({ "description": "`note_prompt`: the text, with its macros left unresolved." }), "role": Schema.Number.annotate({ "description": "`note_role`: whose turn it goes in as, for position 1: 0 system, 1\nuser, 2 assistant.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The author's note of one chat, the five keys\n`public/scripts/extensions/authors-note.js` keeps in `chat_metadata`. A\nread answers the note the prompt builder would use: the chat's own keys\nover the defaults in `extension_settings.note`.", "identifier": "chats.Note" })

export type Chats_Page = { readonly "header"?: Schema.Json, readonly "messages": globalThis.ReadonlyArray<Schema.Json>, readonly "note": Chats_Note, readonly "revision": string, readonly "start": number, readonly "total": number, readonly "total_cost"?: number | null } & { readonly [x: string]: Schema.Json }

export const Chats_Page = Schema.StructWithRest(Schema.Struct({ "header": Schema.optionalKey(Schema.Json.annotate({ "expected": "JSON value", "description": "The chat's first line, `chat_metadata` and all, or nothing for a file\nthat has none." })), "messages": Schema.Array(Schema.Json.annotate({ "expected": "JSON value" })).annotate({ "description": "The messages, every key as the file holds it." }), "note": Schema.suspend((): Schema.Codec<Chats_Note> => Chats_Note).annotate({ "description": "The author's note the chat is read with, so that a client shows the\nnote in force without reading the settings for its defaults." }), "revision": Schema.String.annotate({ "description": "What every change to the chat sends back, so that a change made\nagainst an older read is refused." }), "start": Schema.Number.annotate({ "description": "The index of the page's first message." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "total": Schema.Number.annotate({ "description": "How many messages the whole chat holds." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "total_cost": Schema.optionalKey(Schema.Union([Schema.Finite, Schema.Null]).annotate({ "description": "Total USD billed across every message and swipe in this chat, when any\ncost is recorded.", "format": "double" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One page of a chat.", "identifier": "chats.Page" })

export type Chats_Background = { readonly "name"?: string | null } & { readonly [x: string]: Schema.Json }

export const Chats_Background = Schema.StructWithRest(Schema.Struct({ "name": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The file name of a background, or nothing to show the chat on the\nbackground every chat is shown on." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Which background a chat is shown on.", "identifier": "chats.Background" })

export type Data_bank_Listed = { readonly "created"?: number, readonly "name": string, readonly "size"?: number, readonly "url": string, readonly "disabled": boolean } & { readonly [x: string]: Schema.Json }

export const Data_bank_Listed = Schema.StructWithRest(Schema.Struct({ "created": Schema.optionalKey(Schema.Number.annotate({ "description": "When it was uploaded, in milliseconds since the epoch.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" }))), "name": Schema.String.annotate({ "description": "The name it was uploaded under." }), "size": Schema.optionalKey(Schema.Number.annotate({ "description": "Its length in bytes.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))), "url": Schema.String.annotate({ "description": "Where the file is stored, `/user/files/<name>`." }), "disabled": Schema.Boolean.annotate({ "description": "Whether chats leave it out." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A file of the Data Bank, and whether it is switched off.", "identifier": "data_bank.Listed" })

export type Data_bank_File = { readonly "created"?: number, readonly "name": string, readonly "size"?: number, readonly "url": string } & { readonly [x: string]: Schema.Json }

export const Data_bank_File = Schema.StructWithRest(Schema.Struct({ "created": Schema.optionalKey(Schema.Number.annotate({ "description": "When it was uploaded, in milliseconds since the epoch.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" }))), "name": Schema.String.annotate({ "description": "The name it was uploaded under." }), "size": Schema.optionalKey(Schema.Number.annotate({ "description": "Its length in bytes.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))), "url": Schema.String.annotate({ "description": "Where the file is stored, `/user/files/<name>`." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A file of the Data Bank, as SillyTavern lists it and as\n`POST /api/user/files` answers it.", "identifier": "data_bank.File" })

export type Expressions_Asked = { readonly "index"?: number | null }

export const Expressions_Asked = Schema.Struct({ "index": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "The message the expression is wanted for. The chat is read as if it\nended there, so an older message is classified on its own story.\nLeft out, the chat's last message is classified.", "default": null })) }).annotate({ "description": "Which message to classify.", "identifier": "expressions.Asked" })

export type Expressions_Classified = { readonly "label"?: string | null } & { readonly [x: string]: Schema.Json }

export const Expressions_Classified = Schema.StructWithRest(Schema.Struct({ "label": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The label the classifier named, or `fallback_expression` where it\nnamed none; nothing at all when no fallback is set." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "What a chat's message was classified as.", "identifier": "expressions.Classified" })

export type Groups_Group = { readonly [x: string]: Schema.Json }

export const Groups_Group = Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })).annotate({ "description": "A group as its file holds it: every key of `groups/<id>.json`, which\nSillyTavern's own keys and another tool's alike reach the client\nunchanged. A list adds the `date_added`, `create_date`, `date_last_chat`\nand `chat_size` that `/api/groups/all` works out from the files\n(<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/groups.js>).", "identifier": "groups.Group" })

export type Sd_Mode = "free" | "you" | "face" | "me" | "scene" | "last" | "raw_last" | "background"

export const Sd_Mode = Schema.Literals(["free", "you", "face", "me", "scene", "last", "raw_last", "background"]).annotate({ "description": "What a picture is of, by the trigger word SillyTavern's `/sd` takes.", "identifier": "sd.Mode" })

export type Sd_Asked = { readonly "mode": Sd_Mode, readonly "text"?: string } & { readonly [x: string]: Schema.Json }

export const Sd_Asked = Schema.StructWithRest(Schema.Struct({ "mode": Sd_Mode, "text": Schema.optionalKey(Schema.String.annotate({ "description": "The prompt, for `free`; the message to draw, for `raw_last`. Every\nother mode has the model write the prompt and ignores it." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A picture to draw.", "identifier": "sd.Asked" })

export type Sd_Drawn = { readonly "background"?: string | null, readonly "index"?: number | null, readonly "message"?: { readonly [x: string]: Schema.Json } | null, readonly "negative": string, readonly "prompt": string, readonly "revision": string, readonly "sent": string, readonly "url": string } & { readonly [x: string]: Schema.Json }

export const Sd_Drawn = Schema.StructWithRest(Schema.Struct({ "background": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The background file the chat now shows, for `background`." })), "index": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "The index of the message it went into, nothing for a background." })), "message": Schema.optionalKey(Schema.Union([Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })), Schema.Null]).annotate({ "description": "The message as the chat file now holds it, nothing for a background." })), "negative": Schema.String.annotate({ "description": "What was asked to be kept out. OpenRouter's image generation takes no\nnegative prompt, so it is kept beside the picture rather than sent." }), "prompt": Schema.String.annotate({ "description": "The prompt the picture is of, which the message carries as its\n`title`, as SillyTavern's own does." }), "revision": Schema.String.annotate({ "description": "The chat's revision now." }), "sent": Schema.String.annotate({ "description": "That prompt with the prefixes round it, which is what was sent." }), "url": Schema.String.annotate({ "description": "Where the picture is served: `/api` and this is the file." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The picture that was drawn.", "identifier": "sd.Drawn" })

export type Attachments_FileEntry = { readonly "created": number, readonly "name": string, readonly "size": number, readonly "url": string } & { readonly [x: string]: Schema.Json }

export const Attachments_FileEntry = Schema.StructWithRest(Schema.Struct({ "created": Schema.Number.annotate({ "description": "When it was uploaded, in milliseconds since the Unix epoch.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })), "name": Schema.String.annotate({ "description": "The name it was uploaded under." }), "size": Schema.Number.annotate({ "description": "Its size in bytes.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "url": Schema.String.annotate({ "description": "Where it is served, under `/api`." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A file as a message's `extra.files` holds it.", "identifier": "attachments.FileEntry" })

export type Attachments_Medium = "image" | "video" | "audio"

export const Attachments_Medium = Schema.Literals(["image", "video", "audio"]).annotate({ "description": "What kind of media an entry is.", "identifier": "attachments.Medium" })

export type Attachments_MediaEntry = { readonly "type": Attachments_Medium, readonly "url": string } & { readonly [x: string]: Schema.Json }

export const Attachments_MediaEntry = Schema.StructWithRest(Schema.Struct({ "type": Attachments_Medium, "url": Schema.String.annotate({ "description": "Where it is served, under `/api`." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A picture, video or sound as a message's `extra.media` holds it.", "identifier": "attachments.MediaEntry" })

export type Attachments_Attached = { readonly "files"?: globalThis.ReadonlyArray<Attachments_FileEntry>, readonly "media"?: globalThis.ReadonlyArray<Attachments_MediaEntry> } & { readonly [x: string]: Schema.Json }

export const Attachments_Attached = Schema.StructWithRest(Schema.Struct({ "files": Schema.optionalKey(Schema.Array(Attachments_FileEntry)), "media": Schema.optionalKey(Schema.Array(Attachments_MediaEntry)) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "What a new message carries besides its text: entries an upload answered\nwith.", "identifier": "attachments.Attached" })

export type Chats_Posted = { readonly "attachments"?: Attachments_Attached, readonly "avatar"?: string | null, readonly "hidden"?: boolean, readonly "is_user"?: boolean, readonly "name": string, readonly "revision": string, readonly "text": string } & { readonly [x: string]: Schema.Json }

export const Chats_Posted = Schema.StructWithRest(Schema.Struct({ "attachments": Schema.optionalKey(Schema.suspend((): Schema.Codec<Attachments_Attached> => Attachments_Attached).annotate({ "description": "What it carries besides its text." })), "avatar": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The card file of the group member who sent it. Only a message a\nmember sends in a group chat names one." })), "hidden": Schema.optionalKey(Schema.Boolean.annotate({ "description": "Whether to keep it out of the prompt." })), "is_user": Schema.optionalKey(Schema.Boolean.annotate({ "description": "Whether the user sent it, rather than the character." })), "name": Schema.String.annotate({ "description": "The name it is sent under." }), "revision": Schema.String.annotate({ "description": "The revision the chat was last read at." }), "text": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A message to add at the end of a chat.", "identifier": "chats.Posted" })

export type Chats_Added = { readonly "index": number, readonly "revision": string } & { readonly [x: string]: Schema.Json }

export const Chats_Added = Schema.StructWithRest(Schema.Struct({ "index": Schema.Number.annotate({ "description": "The new message's index, or the new swipe's." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "revision": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The chat's revision after a change, and the index of what it added.", "identifier": "chats.Added" })

export type Chats_Edited = { readonly "revision": string, readonly "text": string } & { readonly [x: string]: Schema.Json }

export const Chats_Edited = Schema.StructWithRest(Schema.Struct({ "revision": Schema.String, "text": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A message's new text.", "identifier": "chats.Edited" })

export type Chats_Changed = { readonly "revision": string } & { readonly [x: string]: Schema.Json }

export const Chats_Changed = Schema.StructWithRest(Schema.Struct({ "revision": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The chat's revision after a change, which the next change sends.", "identifier": "chats.Changed" })

export type Chats_Branched = { readonly "revision": string, readonly "swipe"?: number | null } & { readonly [x: string]: Schema.Json }

export const Chats_Branched = Schema.StructWithRest(Schema.Struct({ "revision": Schema.String.annotate({ "description": "The revision the chat was last read at." }), "swipe": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "The swipe the branch's last message shows; the one it shows now when\nleft out." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Where to branch a chat.", "identifier": "chats.Branched" })

export type Chats_Copied = { readonly "name": string, readonly "parent_revision": string, readonly "revision": string } & { readonly [x: string]: Schema.Json }

export const Chats_Copied = Schema.StructWithRest(Schema.Struct({ "name": Schema.String.annotate({ "description": "The new chat's name." }), "parent_revision": Schema.String.annotate({ "description": "The revision of the chat it was made from, which its next change\nsends." }), "revision": Schema.String.annotate({ "description": "The new chat's revision." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The new chat, and the chat it was made from, which now links to it.", "identifier": "chats.Copied" })

export type Chats_Checkpointed = { readonly "name"?: string | null, readonly "revision": string } & { readonly [x: string]: Schema.Json }

export const Chats_Checkpointed = Schema.StructWithRest(Schema.Struct({ "name": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The checkpoint's name; `<chat> - Checkpoint #<n>` when left out or\nempty." })), "revision": Schema.String.annotate({ "description": "The revision the chat was last read at." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "What to call a checkpoint.", "identifier": "chats.Checkpointed" })

export type Chats_Hidden = { readonly "hidden": boolean, readonly "revision": string } & { readonly [x: string]: Schema.Json }

export const Chats_Hidden = Schema.StructWithRest(Schema.Struct({ "hidden": Schema.Boolean, "revision": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Whether a message is kept out of the prompt.", "identifier": "chats.Hidden" })

export type Chats_Picked = { readonly "revision": string, readonly "swipe": number } & { readonly [x: string]: Schema.Json }

export const Chats_Picked = Schema.StructWithRest(Schema.Struct({ "revision": Schema.String, "swipe": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Which swipe a message shows.", "identifier": "chats.Picked" })

export type Chats_Swiped = { readonly "revision": string, readonly "text": string } & { readonly [x: string]: Schema.Json }

export const Chats_Swiped = Schema.StructWithRest(Schema.Struct({ "revision": Schema.String, "text": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The text of a new swipe.", "identifier": "chats.Swiped" })

export type Translate_Wished = { readonly "auto"?: boolean, readonly "revision": string } & { readonly [x: string]: Schema.Json }

export const Translate_Wished = Schema.StructWithRest(Schema.Struct({ "auto": Schema.optionalKey(Schema.Boolean.annotate({ "description": "Whether this is the translation a new message gets on its own, which\nhappens only when `auto_mode` asks for one and the message is a reply\nwith no translation yet. Such a request answers `translated: false`\nand changes nothing when the settings do not ask for it, so every\ndevice may send it after each reply." })), "revision": Schema.String.annotate({ "description": "The revision the chat was last read at." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "What a message's translation is made against.", "identifier": "translate.Wished" })

export type Translate_Translated = { readonly "revision": string, readonly "translated": boolean } & { readonly [x: string]: Schema.Json }

export const Translate_Translated = Schema.StructWithRest(Schema.Struct({ "revision": Schema.String.annotate({ "description": "The chat's revision, which the next change names: the one it already\nhad when nothing was written." }), "translated": Schema.Boolean.annotate({ "description": "Whether the message holds a translation now." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "What a message's translation left behind.", "identifier": "translate.Translated" })

export type Chats_Renamed = { readonly "name": string, readonly "revision": string } & { readonly [x: string]: Schema.Json }

export const Chats_Renamed = Schema.StructWithRest(Schema.Struct({ "name": Schema.String, "revision": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A new name for a chat.", "identifier": "chats.Renamed" })

export type Chats_Noted = { readonly "depth": number, readonly "interval": number, readonly "position": number, readonly "prompt": string, readonly "role": number, readonly "revision": string } & { readonly [x: string]: Schema.Json }

export const Chats_Noted = Schema.StructWithRest(Schema.Struct({ "depth": Schema.Number.annotate({ "description": "`note_depth`: how many messages from the end it goes in at, for\nposition 1.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })), "interval": Schema.Number.annotate({ "description": "`note_interval`: the note goes in every this many messages the persona\nsends. Zero or less turns it off, and one puts it in every turn.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })), "position": Schema.Number.annotate({ "description": "`note_position`: 0 after the main prompt, 1 in the chat `depth`\nmessages from the end, 2 before the main prompt, -1 nowhere.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })), "prompt": Schema.String.annotate({ "description": "`note_prompt`: the text, with its macros left unresolved." }), "role": Schema.Number.annotate({ "description": "`note_role`: whose turn it goes in as, for position 1: 0 system, 1\nuser, 2 assistant.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })), "revision": Schema.String.annotate({ "description": "The revision the chat was last read at." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A new author's note for a chat.", "identifier": "chats.Noted" })

export type Script_Opened = { readonly "ran": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Script_Opened = Schema.StructWithRest(Schema.Struct({ "ran": Schema.Array(Schema.String).annotate({ "description": "The quick replies that ran, each as `Set.Label`." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "What opening a chat ran.", "identifier": "script.Opened" })

export type Chats_Locked = { readonly "avatar"?: string | null } & { readonly [x: string]: Schema.Json }

export const Chats_Locked = Schema.StructWithRest(Schema.Struct({ "avatar": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The avatar of a persona, or nothing to leave the chat to the default\npersona." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Which persona a chat is written with.", "identifier": "chats.Locked" })

export type Quick_replies_Shown = { readonly "is_visible"?: boolean, readonly "set": string } & { readonly [x: string]: Schema.Json }

export const Quick_replies_Shown = Schema.StructWithRest(Schema.Struct({ "is_visible": Schema.optionalKey(Schema.Boolean), "set": Schema.String.annotate({ "description": "The name of a set, whether or not a file of that name is there." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One set of a set list: which set, and whether its buttons are shown.", "identifier": "quick_replies.Shown" })

export type Quick_replies_Picked = { readonly "sets": globalThis.ReadonlyArray<Quick_replies_Shown> } & { readonly [x: string]: Schema.Json }

export const Quick_replies_Picked = Schema.StructWithRest(Schema.Struct({ "sets": Schema.Array(Quick_replies_Shown) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The sets a set list holds, in the order their buttons are drawn in.", "identifier": "quick_replies.Picked" })

export type Reply_Kind = "send" | "regenerate" | "swipe" | "continue" | "impersonate" | "quiet"

export const Reply_Kind = Schema.Literals(["send", "regenerate", "swipe", "continue", "impersonate", "quiet"]).annotate({ "description": "What the reply does.", "identifier": "reply.Kind" })

export type Reply_Asked = { readonly "attachments"?: Attachments_Attached, readonly "kind"?: Reply_Kind, readonly "model"?: string | null, readonly "revision": string, readonly "text"?: string } & { readonly [x: string]: Schema.Json }

export const Reply_Asked = Schema.StructWithRest(Schema.Struct({ "attachments": Schema.optionalKey(Schema.suspend((): Schema.Codec<Attachments_Attached> => Attachments_Attached).annotate({ "description": "What the user's new message carries besides its text, for `send`." })), "kind": Schema.optionalKey(Reply_Kind), "model": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The model to ask, over the one the selected preset names." })), "revision": Schema.String.annotate({ "description": "The revision the chat was last read at." }), "text": Schema.optionalKey(Schema.String.annotate({ "description": "The user's new message, for `send`, where empty sends none; the\ninstruction, for `quiet`." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A reply to ask for.", "identifier": "reply.Asked" })

export type Reply_Failed = { readonly "error": string, readonly "id": string } & { readonly [x: string]: Schema.Json }

export const Reply_Failed = Schema.StructWithRest(Schema.Struct({ "error": Schema.String, "id": Schema.String.annotate({ "description": "The call's id." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A call that failed.", "identifier": "reply.Failed" })

export type Reply_Origin = { readonly "identifier": string, readonly "kind": "prompt" } & { readonly [x: string]: Schema.Json } | { readonly "kind": "new_chat" } & { readonly [x: string]: Schema.Json } | { readonly "kind": "new_example_chat" } & { readonly [x: string]: Schema.Json } | { readonly "block": number, readonly "kind": "example", readonly "message": number } & { readonly [x: string]: Schema.Json } | { readonly "index": number, readonly "kind": "chat_message" } & { readonly [x: string]: Schema.Json } | { readonly "depth": number, readonly "kind": "at_depth", readonly "parts": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json } | { readonly "kind": "empty_user_message" } & { readonly [x: string]: Schema.Json } | { readonly "kind": "continue_nudge" } & { readonly [x: string]: Schema.Json } | { readonly "index": number, readonly "kind": "continue_prefill" } & { readonly [x: string]: Schema.Json } | { readonly "kind": "assistant_prefill" } & { readonly [x: string]: Schema.Json } | { readonly "kind": "quiet_prompt" } & { readonly [x: string]: Schema.Json } | { readonly "index": number, readonly "kind": "tool_calls" } & { readonly [x: string]: Schema.Json } | { readonly "index": number, readonly "kind": "tool_result" } & { readonly [x: string]: Schema.Json }

export const Reply_Origin = Schema.Union([Schema.StructWithRest(Schema.Struct({ "identifier": Schema.String, "kind": Schema.Literal("prompt") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A prompt or marker of the preset, by its identifier." }), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("new_chat") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("new_example_chat") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]), Schema.StructWithRest(Schema.Struct({ "block": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "kind": Schema.Literal("example"), "message": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One message of a block of the card's dialogue examples." }), Schema.StructWithRest(Schema.Struct({ "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "kind": Schema.Literal("chat_message") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A message of the chat, by its index." }), Schema.StructWithRest(Schema.Struct({ "depth": Schema.Number.annotate({ "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })), "kind": Schema.Literal("at_depth"), "parts": Schema.Array(Schema.String) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Texts injected `depth` messages from the end of the chat." }), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("empty_user_message") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("continue_nudge") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]), Schema.StructWithRest(Schema.Struct({ "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "kind": Schema.Literal("continue_prefill") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The message to continue, by its index, sent last." }), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("assistant_prefill") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("quiet_prompt") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The instruction of a `quiet` reply." }), Schema.StructWithRest(Schema.Struct({ "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "kind": Schema.Literal("tool_calls") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The tool calls the chat's message keeps, by its index." }), Schema.StructWithRest(Schema.Struct({ "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "kind": Schema.Literal("tool_result") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The result of one of them." })], { mode: "oneOf" }).annotate({ "description": "What put a message in the prompt.", "identifier": "reply.Origin" })

export type Reply_CacheBreak = { readonly "at": number, readonly "now"?: Reply_Origin | null, readonly "was": Reply_Origin } & { readonly [x: string]: Schema.Json }

export const Reply_CacheBreak = Schema.StructWithRest(Schema.Struct({ "at": Schema.Number.annotate({ "description": "The index of the first message that differs." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "now": Schema.optionalKey(Schema.Union([Schema.suspend((): Schema.Codec<Reply_Origin> => Reply_Origin).annotate({ "description": "What put it there now, nothing when the prompt ends sooner." }), Schema.Null], { mode: "oneOf" })), "was": Schema.suspend((): Schema.Codec<Reply_Origin> => Reply_Origin).annotate({ "description": "What put the message there in the earlier prompt." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Where the prompt stopped starting with the one the chat sent last, ahead\nof the deepest cache breakpoint, so the provider could not read the whole\ncached prefix back.", "identifier": "reply.CacheBreak" })

export type Reply_Ended = "stop" | "length" | "refused" | "stopped" | "failed"

export const Reply_Ended = Schema.Literals(["stop", "length", "refused", "stopped", "failed"]).annotate({ "description": "Why a reply ended.", "identifier": "reply.Ended" })

export type Reply_LeftOut = { readonly "message": number, readonly "reason": string, readonly "url": string } & { readonly [x: string]: Schema.Json }

export const Reply_LeftOut = Schema.StructWithRest(Schema.Struct({ "message": Schema.Number.annotate({ "description": "The index in the chat of the message that carries it." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "reason": Schema.String, "url": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "An attachment the prompt goes without, and why.", "identifier": "reply.LeftOut" })

export type Reply_Used = { readonly "cached": number, readonly "completion": number, readonly "cost"?: number | null, readonly "prompt": number } & { readonly [x: string]: Schema.Json }

export const Reply_Used = Schema.StructWithRest(Schema.Struct({ "cached": Schema.Number.annotate({ "description": "The tokens of the prompt read from the provider's cache.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "completion": Schema.Number.annotate({ "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "cost": Schema.optionalKey(Schema.Union([Schema.Finite, Schema.Null]).annotate({ "description": "Total USD billed for the reply, when reported or known from model pricing.", "format": "double" })), "prompt": Schema.Number.annotate({ "description": "Every token of the prompt, cached or not.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The tokens and USD cost a reply was billed for.", "identifier": "reply.Used" })

export type Reply_Streamed = { readonly "index": number, readonly "revision": string, readonly "type": "saved" } & { readonly [x: string]: Schema.Json } | { readonly "text": string, readonly "type": "text" } & { readonly [x: string]: Schema.Json } | { readonly "text": string, readonly "type": "reasoning" } & { readonly [x: string]: Schema.Json } | { readonly "failed": globalThis.ReadonlyArray<Reply_Failed>, readonly "index": number, readonly "message": { readonly [x: string]: Schema.Json }, readonly "revision": string, readonly "type": "tools" } & { readonly [x: string]: Schema.Json } | { readonly "cache_break"?: Reply_CacheBreak | null, readonly "error"?: Error | null, readonly "finish": Reply_Ended, readonly "index"?: number | null, readonly "left_out": globalThis.ReadonlyArray<Reply_LeftOut>, readonly "message"?: { readonly [x: string]: Schema.Json } | null, readonly "revision": string, readonly "swipe"?: number | null, readonly "text"?: string | null, readonly "usage"?: Reply_Used | null, readonly "type": "done" } & { readonly [x: string]: Schema.Json }

export const Reply_Streamed = Schema.Union([Schema.StructWithRest(Schema.Struct({ "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "revision": Schema.String, "type": Schema.Literal("saved") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The `saved` event: the user's message is in the chat." }), Schema.StructWithRest(Schema.Struct({ "text": Schema.String, "type": Schema.Literal("text") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A `text` or `reasoning` event: the next piece of the reply." }), Schema.StructWithRest(Schema.Struct({ "text": Schema.String, "type": Schema.Literal("reasoning") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A `text` or `reasoning` event: the next piece of the reply." }), Schema.StructWithRest(Schema.Struct({ "failed": Schema.Array(Reply_Failed).annotate({ "description": "The calls that failed. The model was sent each failure as the call's\nresult." }), "index": Schema.Number.annotate({ "description": "The index of the message that keeps the calls." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "message": Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })).annotate({ "description": "That message as the chat file holds it." }), "revision": Schema.String.annotate({ "description": "The chat's revision now." }), "type": Schema.Literal("tools") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The `tools` event: the calls of one round ran and went into the chat. A\ngroup's regenerate that has said nothing yet still holds them back, and\nthey go in with its text." }), Schema.StructWithRest(Schema.Struct({ "cache_break": Schema.optionalKey(Schema.Union([Reply_CacheBreak, Schema.Null], { mode: "oneOf" })), "error": Schema.optionalKey(Schema.Union([Schema.suspend((): Schema.Codec<Error> => Error).annotate({ "description": "What went wrong, with the provider or with saving. What arrived before\nit is saved all the same." }), Schema.Null], { mode: "oneOf" })), "finish": Reply_Ended, "index": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "The index of the message the reply went into, nothing when no text\narrived and the chat is as it was." })), "left_out": Schema.Array(Reply_LeftOut).annotate({ "description": "The attachments the prompt went without, and why." }), "message": Schema.optionalKey(Schema.Union([Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })), Schema.Null]).annotate({ "description": "The message as the chat file now holds it." })), "revision": Schema.String.annotate({ "description": "The chat's revision now, which the next change sends." }), "swipe": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "The swipe the reply became, for `swipe`." })), "text": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The finished text of an `impersonate` or `quiet` reply, which the chat\ndoes not keep." })), "usage": Schema.optionalKey(Schema.Union([Schema.suspend((): Schema.Codec<Reply_Used> => Reply_Used).annotate({ "description": "The tokens of every request the reply made, its tool rounds summed." }), Schema.Null], { mode: "oneOf" })), "type": Schema.Literal("done") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The `done` event, which ends the stream: the chat as the reply left it." })], { mode: "oneOf" }).annotate({ "description": "One event of a character's reply stream, as the event's data. Its `type` is\nthe event's name, so a client that reads only the data can tell `saved`\nfrom `done` and `text` from `reasoning`.", "identifier": "reply.Streamed" })

export type Reply_ShownLore = { readonly "book": string, readonly "place": string, readonly "title": string, readonly "tokens": number, readonly "uid": number } & { readonly [x: string]: Schema.Json }

export const Reply_ShownLore = Schema.StructWithRest(Schema.Struct({ "book": Schema.String, "place": Schema.String, "title": Schema.String, "tokens": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "uid": Schema.Number.annotate({ "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One lorebook entry that activated for the prompt.", "identifier": "reply.ShownLore" })

export type Reply_Shown = { readonly "content": string, readonly "name"?: string | null, readonly "role": string, readonly "source": Reply_Origin, readonly "tokens": number } & { readonly [x: string]: Schema.Json }

export const Reply_Shown = Schema.StructWithRest(Schema.Struct({ "content": Schema.String, "name": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The name a dialogue example carries, which the provider is not sent." })), "role": Schema.String.annotate({ "description": "`system`, `user` or `assistant`." }), "source": Reply_Origin, "tokens": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One message of the prompt and what put it there.", "identifier": "reply.Shown" })

export type Reply_Prompt = { readonly "cached_until"?: number | null, readonly "exceeded"?: string | null, readonly "left_out": globalThis.ReadonlyArray<Reply_LeftOut>, readonly "lore": globalThis.ReadonlyArray<Reply_ShownLore>, readonly "lore_over_budget": boolean, readonly "max_context": number, readonly "messages": globalThis.ReadonlyArray<Reply_Shown>, readonly "model": string, readonly "stops": globalThis.ReadonlyArray<string>, readonly "text"?: string | null, readonly "tokens": number } & { readonly [x: string]: Schema.Json }

export const Reply_Prompt = Schema.StructWithRest(Schema.Struct({ "cached_until": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "Index into `messages` of the deepest cache breakpoint, when caching marks\nthe prompt." })), "exceeded": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The preset prompt the budget ran out on, when it did. The prompt holds\nwhat fitted before it." })), "left_out": Schema.Array(Reply_LeftOut).annotate({ "description": "The attachments the prompt goes without, and why." }), "lore": Schema.Array(Reply_ShownLore).annotate({ "description": "The lorebook entries activated for this prompt." }), "lore_over_budget": Schema.Boolean.annotate({ "description": "Whether the world info token budget cut activation short." }), "max_context": Schema.Number.annotate({ "description": "The prompt budget in tokens for this turn (context window minus reply length)." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "messages": Schema.Array(Reply_Shown), "model": Schema.String, "stops": Schema.Array(Schema.String).annotate({ "description": "The strings a text completion stops at." }), "text": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The prompt of a text completion turn, as one string. `messages` is\nempty then." })), "tokens": Schema.Number.annotate({ "description": "What the prompt costs against the preset's budget." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The prompt a reply would be asked with, as the provider would get it.", "identifier": "reply.Prompt" })

export type Script_Asked = { readonly "script": string } & { readonly [x: string]: Schema.Json }

export const Script_Asked = Schema.StructWithRest(Schema.Struct({ "script": Schema.String.annotate({ "description": "The script, as a user would type it into the chat input." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A script to run.", "identifier": "script.Asked" })

export type Script_Streamed = { readonly "text": string, readonly "type": "output" } & { readonly [x: string]: Schema.Json } | { readonly "answer"?: number | null, readonly "command": string, readonly "data": { readonly [x: string]: Schema.Json }, readonly "type": "effect" } & { readonly [x: string]: Schema.Json } | { readonly "pipe": string, readonly "type": "done" } & { readonly [x: string]: Schema.Json } | { readonly "column"?: number | null, readonly "command"?: string | null, readonly "line"?: number | null, readonly "message": string, readonly "quiet": boolean, readonly "type": "error" } & { readonly [x: string]: Schema.Json }

export const Script_Streamed = Schema.Union([Schema.StructWithRest(Schema.Struct({ "text": Schema.String, "type": Schema.Literal("output") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "An `output` event: text a command wrote for the client to show." }), Schema.StructWithRest(Schema.Struct({ "answer": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "The ticket a reply carries, when the run waits for one.", "format": "int64" })), "command": Schema.String, "data": Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })), "type": Schema.Literal("effect") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "An `effect` event: something only the client can do, such as a toast or a\ndialog. `command` names the command that asked and `data` is what it asked\nwith, in the shape that command's group defines." }), Schema.StructWithRest(Schema.Struct({ "pipe": Schema.String.annotate({ "description": "The value the last command left in the pipe." }), "type": Schema.Literal("done") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The `done` event, which ends the stream: the run finished." }), Schema.StructWithRest(Schema.Struct({ "column": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "The column it stands at, counted from 1." })), "command": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The command that refused, when the failure names one." })), "line": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "The line it stands on, counted from 1." })), "message": Schema.String, "quiet": Schema.Boolean.annotate({ "description": "Whether `/abort quiet=true` asked for the message to stay hidden." }), "type": Schema.Literal("error") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The `error` event, which ends the stream: the run stopped before its last\ncommand." })], { mode: "oneOf" }).annotate({ "description": "One event of a script run, as the event's data. Its `type` is the event's\nname, so a client that reads only the data can tell `done` from `error`.", "identifier": "script.Streamed" })

export type Script_Answered = { readonly "value": string } & { readonly [x: string]: Schema.Json }

export const Script_Answered = Schema.StructWithRest(Schema.Struct({ "value": Schema.String.annotate({ "description": "What the client did: the text `/input` was given, the label `/buttons`\nwas pressed on, the handle `/loader-show` handed out. An empty text is\na cancelled dialog, which is what SillyTavern's commands return for\none." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The value an effect was waiting for.", "identifier": "script.Answered" })

export type Summary_Shown = { readonly "index"?: number | null, readonly "revision": string, readonly "summary"?: string | null } & { readonly [x: string]: Schema.Json }

export const Summary_Shown = Schema.StructWithRest(Schema.Struct({ "index": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "The index of the message it is on." })), "revision": Schema.String.annotate({ "description": "The chat's revision, which the next change sends." }), "summary": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The summary, nothing when the chat holds none." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A chat's latest summary.", "identifier": "summary.Shown" })

export type Summary_Written = { readonly "revision": string, readonly "text": string } & { readonly [x: string]: Schema.Json }

export const Summary_Written = Schema.StructWithRest(Schema.Struct({ "revision": Schema.String.annotate({ "description": "The revision the chat was last read at." }), "text": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A summary written by hand.", "identifier": "summary.Written" })

export type Chats_Linked = { readonly "name"?: string | null } & { readonly [x: string]: Schema.Json }

export const Chats_Linked = Schema.StructWithRest(Schema.Struct({ "name": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The name of a lorebook, or nothing to leave the chat without one." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Which lorebook a chat draws on.", "identifier": "chats.Linked" })

export type Chats_Imported = { readonly "names": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Chats_Imported = Schema.StructWithRest(Schema.Struct({ "names": Schema.Array(Schema.String).annotate({ "description": "Their names, in the order the file holds them." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The chats an import made.", "identifier": "chats.Imported" })

export type Characters_Renamed = { readonly "name": string } & { readonly [x: string]: Schema.Json }

export const Characters_Renamed = Schema.StructWithRest(Schema.Struct({ "name": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The new name of a character.", "identifier": "characters.Renamed" })

export type Expressions_Sprite = { readonly "label": string, readonly "name": string, readonly "version": number } & { readonly [x: string]: Schema.Json }

export const Expressions_Sprite = Schema.StructWithRest(Schema.Struct({ "label": Schema.String.annotate({ "description": "The expression it is shown for: the file name, lower case, cut at the\nfirst `-` or `.`, so that `joy`, `joy-1` and `joy.expressive` all\nanswer for `joy`." }), "name": Schema.String.annotate({ "description": "The file's name without its extension, which names it in a route." }), "version": Schema.Number.annotate({ "description": "When the file was last written, in milliseconds since the Unix epoch.\nA reader that asks for the sprite under this number is never shown a\nreplaced sprite from its cache.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One sprite file of a character.", "identifier": "expressions.Sprite" })

export type Worlds_Linked = { readonly "name"?: string | null } & { readonly [x: string]: Schema.Json }

export const Worlds_Linked = Schema.StructWithRest(Schema.Struct({ "name": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The name of a lorebook, or nothing to leave it linked to none." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Which lorebook something is linked to.", "identifier": "worlds.Linked" })

export type Worlds_CharacterBooks = { readonly "names": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Worlds_CharacterBooks = Schema.StructWithRest(Schema.Struct({ "names": Schema.Array(Schema.String) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Extra lorebooks linked to one character (`charLore`).", "identifier": "worlds.CharacterBooks" })

export type Chats_RecentChat = { readonly "last_date": Schema.Json, readonly "last_message": string, readonly "messages": number, readonly "name": string, readonly "size": string, readonly "card": string } & { readonly [x: string]: Schema.Json }

export const Chats_RecentChat = Schema.StructWithRest(Schema.Struct({ "last_date": Schema.Json.annotate({ "expected": "JSON value", "description": "When the last message was sent, in whichever form the file holds it." }), "last_message": Schema.String.annotate({ "description": "The text of the last message." }), "messages": Schema.Number.annotate({ "description": "How many messages it holds." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "name": Schema.String.annotate({ "description": "The file name without `.jsonl`, which every other route names the\nchat by." }), "size": Schema.String.annotate({ "description": "The file's length, as SillyTavern formats it: `1.21KB`." }), "card": Schema.String.annotate({ "description": "The card's file name without `.png`." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One chat of any card.", "identifier": "chats.RecentChat" })

export type Chats_Found = { readonly "card"?: string | null, readonly "chat": string, readonly "group"?: string | null, readonly "message": number, readonly "text": string } & { readonly [x: string]: Schema.Json }

export const Chats_Found = Schema.StructWithRest(Schema.Struct({ "card": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The card whose chat it is, for a character's chat." })), "chat": Schema.String, "group": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The id of the group whose chat it is, for a group chat." })), "message": Schema.Number.annotate({ "description": "The message's index in the chat, as the message routes take it." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "text": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A message that matched a search.", "identifier": "chats.Found" })

export type Connection_Offered = { readonly "id": string, readonly "name": string } & { readonly [x: string]: Schema.Json }

export const Connection_Offered = Schema.StructWithRest(Schema.Struct({ "id": Schema.String.annotate({ "description": "The name requests and keys go by." }), "name": Schema.String.annotate({ "description": "The name to show a person." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A provider replies can come from.", "identifier": "connection.Offered" })

export type Connection_Shown = { readonly "model"?: string | null, readonly "provider": string, readonly "providers": globalThis.ReadonlyArray<Connection_Offered>, readonly "url"?: string | null } & { readonly [x: string]: Schema.Json }

export const Connection_Shown = Schema.StructWithRest(Schema.Struct({ "model": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The model replies ask the provider for: the one the settings keep for\nit, else the selected preset's, and none when neither names one." })), "provider": Schema.String.annotate({ "description": "The provider, as SillyTavern's `chat_completion_source` names it:\n`openrouter`, `claude`, `makersuite` ..." }), "providers": Schema.Array(Connection_Offered).annotate({ "description": "Every provider replies can come from, in the order to offer them." }), "url": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "A custom server's URL, for the `custom` provider." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The chat completion provider replies come from, and the model kept for it.", "identifier": "connection.Shown" })

export type Connection_Chosen = { readonly "model"?: string | null, readonly "provider": string, readonly "url"?: string | null } & { readonly [x: string]: Schema.Json }

export const Connection_Chosen = Schema.StructWithRest(Schema.Struct({ "model": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The model to keep for it. Left out, the model it kept before stays." })), "provider": Schema.String, "url": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "A custom server's URL. Left out, the URL kept before stays." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The provider to send replies to from now on.", "identifier": "connection.Chosen" })

export type Text_Picked = { readonly "name"?: string | null, readonly "names": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Text_Picked = Schema.StructWithRest(Schema.Struct({ "name": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The name the settings select, whether or not a file of that name is\nstill in the folder." })), "names": Schema.Array(Schema.String) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "What a folder of templates or presets has selected, and every name it\nholds.", "identifier": "text.Picked" })

export type Text_Shown = { readonly "context": Text_Picked, readonly "instruct": Text_Picked, readonly "instruct_on": boolean, readonly "kind": string, readonly "kinds": globalThis.ReadonlyArray<Connection_Offered>, readonly "model"?: string | null, readonly "preset": Text_Picked, readonly "selected": boolean, readonly "sysprompt": Text_Picked, readonly "sysprompt_on": boolean, readonly "url"?: string | null } & { readonly [x: string]: Schema.Json }

export const Text_Shown = Schema.StructWithRest(Schema.Struct({ "context": Schema.suspend((): Schema.Codec<Text_Picked> => Text_Picked).annotate({ "description": "The context template, whose story string carries the character." }), "instruct": Schema.suspend((): Schema.Codec<Text_Picked> => Text_Picked).annotate({ "description": "The instruct template, which wraps each message." }), "instruct_on": Schema.Boolean.annotate({ "description": "Whether the prompt is laid out in the instruct template's format:\n`power_user.instruct.enabled`." }), "kind": Schema.String.annotate({ "description": "The server type, as SillyTavern's `type` names it: `llamacpp`,\n`koboldcpp`, `ooba` ..." }), "kinds": Schema.Array(Connection_Offered).annotate({ "description": "Every server type taverne can ask, in the order to offer them. A\nfolder may name one that is not here, which taverne cannot ask yet." }), "model": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The model to ask for, for a server that serves more than the one it\nloaded." })), "preset": Schema.suspend((): Schema.Codec<Text_Picked> => Text_Picked).annotate({ "description": "The sampler preset, which `textgenerationwebui_settings` holds the\nsettings of." }), "selected": Schema.Boolean.annotate({ "description": "Whether replies come from this server rather than a chat completion\nprovider, which is what `main_api` selects." }), "sysprompt": Schema.suspend((): Schema.Codec<Text_Picked> => Text_Picked).annotate({ "description": "The system prompt, which tells the model what the chat is." }), "sysprompt_on": Schema.Boolean.annotate({ "description": "Whether the system prompt opens the prompt:\n`power_user.sysprompt.enabled`." }), "url": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The server's address, if the settings keep one for this type." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The text completion connection, as `textgenerationwebui_settings` and\n`power_user` hold it.", "identifier": "text.Shown" })

export type Text_Chosen = { readonly "context"?: string | null, readonly "instruct"?: string | null, readonly "instruct_on"?: boolean | null, readonly "kind"?: string | null, readonly "model"?: string | null, readonly "preset"?: string | null, readonly "selected"?: boolean | null, readonly "sysprompt"?: string | null, readonly "sysprompt_on"?: boolean | null, readonly "url"?: string | null } & { readonly [x: string]: Schema.Json }

export const Text_Chosen = Schema.StructWithRest(Schema.Struct({ "context": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])), "instruct": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The instruct template to put in place, by name. Whether instruct mode\nis on is `instruct_on`'s to say, as it is two controls in SillyTavern." })), "instruct_on": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null])), "kind": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])), "model": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])), "preset": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The sampler preset to select, by name: its settings land in\n`textgenerationwebui_settings`, so the next reply is asked with them." })), "selected": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "`true` to send replies to this server from now on, `false` to send\nthem to the chat completion provider instead." })), "sysprompt": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The system prompt to put in place, by name. Whether it is on is\n`sysprompt_on`'s to say, as it is two controls in SillyTavern." })), "sysprompt_on": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null])), "url": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The address of the server type in force once this change is made." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "What to change about the text completion connection. A field left out\nstays as it was.", "identifier": "text.Chosen" })

export type Data_bank_Switched = { readonly "disabled": boolean, readonly "url": string } & { readonly [x: string]: Schema.Json }

export const Data_bank_Switched = Schema.StructWithRest(Schema.Struct({ "disabled": Schema.Boolean, "url": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A file switched off or back on.", "identifier": "data_bank.Switched" })

export type Discover_DeckFilter = "all" | "unchatted" | "favourites"

export const Discover_DeckFilter = Schema.Literals(["all", "unchatted", "favourites"]).annotate({ "description": "Which subset of cards enters the Discover deck.", "identifier": "discover.DeckFilter" })

export type Discover_DeckMode = "for_you" | "shuffle"

export const Discover_DeckMode = Schema.Literals(["for_you", "shuffle"]).annotate({ "description": "How the Discover deck orders eligible cards.", "identifier": "discover.DeckMode" })

export type Discover_DeckRequest = { readonly "exclude"?: globalThis.ReadonlyArray<string>, readonly "filter"?: Discover_DeckFilter, readonly "limit"?: number | null, readonly "mode"?: Discover_DeckMode, readonly "seed"?: number, readonly "session_id"?: string }

export const Discover_DeckRequest = Schema.Struct({ "exclude": Schema.optionalKey(Schema.Array(Schema.String).annotate({ "default": [] })), "filter": Schema.optionalKey(Schema.suspend((): Schema.Codec<Discover_DeckFilter> => Discover_DeckFilter).annotate({ "default": "all" })), "limit": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "default": null })), "mode": Schema.optionalKey(Schema.suspend((): Schema.Codec<Discover_DeckMode> => Discover_DeckMode).annotate({ "default": "for_you" })), "seed": Schema.optionalKey(Schema.Number.annotate({ "default": 0, "format": "int32" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))), "session_id": Schema.optionalKey(Schema.String.annotate({ "default": "" })) }).annotate({ "description": "Request body for fetching the next ranked batch of Discover cards.", "identifier": "discover.DeckRequest" })

export type Discover_DeckCard = { readonly "ai_tags": globalThis.ReadonlyArray<string>, readonly "reason": string, readonly "score": number, readonly "stem": string, readonly "summary": string } & { readonly [x: string]: Schema.Json }

export const Discover_DeckCard = Schema.StructWithRest(Schema.Struct({ "ai_tags": Schema.Array(Schema.String), "reason": Schema.String, "score": Schema.Number.annotate({ "format": "float" }).check(Schema.isFinite().annotate({ "expected": "a finite number" })), "stem": Schema.String, "summary": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One ranked card entry returned by `POST /api/discover/deck`.", "identifier": "discover.DeckCard" })

export type Discover_DeckResponse = { readonly "ai_tags_active": boolean, readonly "cards": globalThis.ReadonlyArray<Discover_DeckCard>, readonly "embeddings_active": boolean, readonly "mode": Discover_DeckMode, readonly "total": number } & { readonly [x: string]: Schema.Json }

export const Discover_DeckResponse = Schema.StructWithRest(Schema.Struct({ "ai_tags_active": Schema.Boolean, "cards": Schema.Array(Discover_DeckCard), "embeddings_active": Schema.Boolean, "mode": Discover_DeckMode, "total": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Ranked Discover deck slice plus metadata on active recommender signals.", "identifier": "discover.DeckResponse" })

export type Discover_StartEmbed = { readonly "force"?: boolean, readonly "model"?: string | null }

export const Discover_StartEmbed = Schema.Struct({ "force": Schema.optionalKey(Schema.Boolean.annotate({ "default": false })), "model": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "Embedding model override: omit or `null` to keep the active/saved model,\n`\"\"` to clear any saved override and return to the configured vector\nsource model, or a model id to save as the override for the active\nsource kind when it differs from the configured model.", "default": null })) }).annotate({ "description": "Request body to start or resume card embedding generation.", "identifier": "discover.StartEmbed" })

export type Discover_JobKind = "embed" | "retag"

export const Discover_JobKind = Schema.Literals(["embed", "retag"]).annotate({ "description": "Which background enrichment job is currently active or ran last.", "identifier": "discover.JobKind" })

export type Discover_JobStatus = { readonly "cancelled": boolean, readonly "done": number, readonly "failed": number, readonly "kind"?: Discover_JobKind | null, readonly "last_error"?: string | null, readonly "model": string, readonly "running": boolean, readonly "total": number } & { readonly [x: string]: Schema.Json }

export const Discover_JobStatus = Schema.StructWithRest(Schema.Struct({ "cancelled": Schema.Boolean, "done": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "failed": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "kind": Schema.optionalKey(Schema.Union([Discover_JobKind, Schema.Null], { mode: "oneOf" })), "last_error": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])), "model": Schema.String, "running": Schema.Boolean, "total": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Live progress snapshot for Discover's background embedding or retagging job.", "identifier": "discover.JobStatus" })

export type Discover_EventAction = "pass" | "chat" | "fav" | "delete"

export const Discover_EventAction = Schema.Literals(["pass", "chat", "fav", "delete"]).annotate({ "description": "A user interaction logged from the Discover swipe deck.", "identifier": "discover.EventAction" })

export type Discover_RecordEvent = { readonly "action": Discover_EventAction, readonly "dwell_ms"?: number | null, readonly "scrolled"?: boolean, readonly "session_id"?: string, readonly "stem": string }

export const Discover_RecordEvent = Schema.Struct({ "action": Discover_EventAction, "dwell_ms": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "format": "int64" })), "scrolled": Schema.optionalKey(Schema.Boolean), "session_id": Schema.optionalKey(Schema.String), "stem": Schema.String }).annotate({ "description": "Request body for recording a Discover swipe interaction.", "identifier": "discover.RecordEvent" })

export type Discover_RecordedEvent = { readonly "id": number } & { readonly [x: string]: Schema.Json }

export const Discover_RecordedEvent = Schema.StructWithRest(Schema.Struct({ "id": Schema.Number.annotate({ "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Confirmation returned when a Discover swipe event is recorded.", "identifier": "discover.RecordedEvent" })

export type Discover_UndoneEvent = { readonly "undone": boolean } & { readonly [x: string]: Schema.Json }

export const Discover_UndoneEvent = Schema.StructWithRest(Schema.Struct({ "undone": Schema.Boolean }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Confirmation returned when undoing a Discover swipe event.", "identifier": "discover.UndoneEvent" })

export type Discover_ResetResult = { readonly "cleared": number } & { readonly [x: string]: Schema.Json }

export const Discover_ResetResult = Schema.StructWithRest(Schema.Struct({ "cleared": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Confirmation returned when resetting Discover swipe history.", "identifier": "discover.ResetResult" })

export type Discover_ApplyMode = "recommender_only" | "merge_card_tags" | "replace_card_tags"

export const Discover_ApplyMode = Schema.Literals(["recommender_only", "merge_card_tags", "replace_card_tags"]).annotate({ "description": "How AI-generated tags are written after GLM-5.2 produces them.", "identifier": "discover.ApplyMode" })

export type Discover_StartRetag = { readonly "apply_mode"?: Discover_ApplyMode, readonly "max_card_chars"?: number | null, readonly "model"?: string | null, readonly "only_missing"?: boolean }

export const Discover_StartRetag = Schema.Struct({ "apply_mode": Schema.optionalKey(Schema.suspend((): Schema.Codec<Discover_ApplyMode> => Discover_ApplyMode).annotate({ "default": "recommender_only" })), "max_card_chars": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "default": null })), "model": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "default": null })), "only_missing": Schema.optionalKey(Schema.Boolean.annotate({ "default": false })) }).annotate({ "description": "Request body to start or resume GLM-5.2 library retagging.", "identifier": "discover.StartRetag" })

export type Discover_CostEstimate = { readonly "embed_estimated_tokens": number, readonly "embed_estimated_usd": number, readonly "embed_pending_cards": number, readonly "retag_all_estimated_usd": number, readonly "retag_estimated_input_tokens": number, readonly "retag_estimated_output_tokens": number, readonly "retag_estimated_usd": number, readonly "retag_pending_cards": number } & { readonly [x: string]: Schema.Json }

export const Discover_CostEstimate = Schema.StructWithRest(Schema.Struct({ "embed_estimated_tokens": Schema.Number.annotate({ "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "embed_estimated_usd": Schema.Number.annotate({ "format": "double" }).check(Schema.isFinite().annotate({ "expected": "a finite number" })), "embed_pending_cards": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "retag_all_estimated_usd": Schema.Number.annotate({ "format": "double" }).check(Schema.isFinite().annotate({ "expected": "a finite number" })), "retag_estimated_input_tokens": Schema.Number.annotate({ "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "retag_estimated_output_tokens": Schema.Number.annotate({ "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "retag_estimated_usd": Schema.Number.annotate({ "format": "double" }).check(Schema.isFinite().annotate({ "expected": "a finite number" })), "retag_pending_cards": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Token and USD cost estimates for embedding and GLM-5.2 retagging.", "identifier": "discover.CostEstimate" })

export type Discover_Status = { readonly "ai_tagged_cards": number, readonly "embed_model": string, readonly "embedded_cards": number, readonly "estimate": Discover_CostEstimate, readonly "event_count": number, readonly "job": Discover_JobStatus, readonly "retag_model": string, readonly "total_cards": number } & { readonly [x: string]: Schema.Json }

export const Discover_Status = Schema.StructWithRest(Schema.Struct({ "ai_tagged_cards": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "embed_model": Schema.String, "embedded_cards": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "estimate": Discover_CostEstimate, "event_count": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "job": Discover_JobStatus, "retag_model": Schema.String, "total_cards": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Library coverage, cost estimates, and active background job status.", "identifier": "discover.Status" })

export type Change = { readonly "card"?: string | null, readonly "chat": string, readonly "kind": "chat", readonly "revision"?: string | null } & { readonly [x: string]: Schema.Json } | { readonly "card": string, readonly "kind": "character" } & { readonly [x: string]: Schema.Json } | { readonly "group": string, readonly "kind": "group" } & { readonly [x: string]: Schema.Json } | { readonly "kind": "world", readonly "world": string } & { readonly [x: string]: Schema.Json } | { readonly "kind": "preset", readonly "preset": string } & { readonly [x: string]: Schema.Json } | { readonly "kind": "quick_reply_set", readonly "set": string } & { readonly [x: string]: Schema.Json } | { readonly "kind": "persona" } & { readonly [x: string]: Schema.Json } | { readonly "kind": "background" } & { readonly [x: string]: Schema.Json } | { readonly "kind": "settings" } & { readonly [x: string]: Schema.Json } | { readonly "card"?: string | null, readonly "chat": string, readonly "kind": "replying", readonly "reasoning": string, readonly "speaker": string, readonly "text": string } & { readonly [x: string]: Schema.Json } | { readonly "card"?: string | null, readonly "chat": string, readonly "kind": "replied" } & { readonly [x: string]: Schema.Json } | { readonly "kind": "assistant" } & { readonly [x: string]: Schema.Json } | { readonly "kind": "resync" } & { readonly [x: string]: Schema.Json }

export const Change = Schema.Union([Schema.StructWithRest(Schema.Struct({ "card": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The card's file name without `.png`, or none for a group chat." })), "chat": Schema.String.annotate({ "description": "The chat's file name without `.jsonl`." }), "kind": Schema.Literal("chat"), "revision": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The chat's revision now, or none once it is gone." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A chat was written, made or deleted." }), Schema.StructWithRest(Schema.Struct({ "card": Schema.String.annotate({ "description": "The card's file name without `.png`." }), "kind": Schema.Literal("character") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A card, or the folder of its chats, was written, made, renamed or\ndeleted." }), Schema.StructWithRest(Schema.Struct({ "group": Schema.String.annotate({ "description": "The group's id." }), "kind": Schema.Literal("group") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A group was written, made or deleted." }), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("world"), "world": Schema.String.annotate({ "description": "The lorebook's name." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A lorebook was written, made or deleted." }), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("preset"), "preset": Schema.String.annotate({ "description": "The preset's name." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A chat completion preset was written, made or deleted." }), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("quick_reply_set"), "set": Schema.String.annotate({ "description": "The set's name." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A quick reply set was written, made or deleted." }), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("persona") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A persona's picture was written, made or deleted." }), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("background") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A background was written, made or deleted." }), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("settings") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The settings or the keys changed." }), Schema.StructWithRest(Schema.Struct({ "card": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The card's file name without `.png`, or none for a group chat." })), "chat": Schema.String.annotate({ "description": "The chat's file name without `.jsonl`." }), "kind": Schema.Literal("replying"), "reasoning": Schema.String, "speaker": Schema.String.annotate({ "description": "The name of the character who replies." }), "text": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A reply to a chat is arriving: all of it that arrived so far. These\ncome at most a few times a second, and are never sent again to a\nreader that reconnects." }), Schema.StructWithRest(Schema.Struct({ "card": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The card's file name without `.png`, or none for a group chat." })), "chat": Schema.String.annotate({ "description": "The chat's file name without `.jsonl`." }), "kind": Schema.Literal("replied") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The reply to a chat ended. When it went into the chat, a `chat`\nchange comes too, before this one or after it." }), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("assistant") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The conversation with the assistant was saved." }), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("resync") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Changes were missed, so whatever the reader holds may be stale: read\nit all again." })], { mode: "oneOf" }).annotate({ "description": "Something in the data folder changed, by taverne or by any other writer,\nSillyTavern and hand edits included; or a reply is arriving.", "identifier": "Change" })

export type Expressions_Settings = { readonly "allowMultiple"?: boolean | null, readonly "api"?: number | null, readonly "custom"?: globalThis.ReadonlyArray<string> | null, readonly "fallback_expression"?: string | null, readonly "filterAvailable"?: boolean | null, readonly "llmPrompt"?: string | null, readonly "rerollIfSame"?: boolean | null }

export const Expressions_Settings = Schema.Struct({ "allowMultiple": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether a label with several sprites shows one of them at random." })), "api": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "Which classifier runs: 2 for `llm`, a quiet generation of the chat, or\n99 for none. SillyTavern's `local`, `extras` and `webllm` classifiers\nrun a model inside its own processes or in the browser, so taverne\noffers neither and turns a request to classify with one down.", "format": "int64" })), "custom": Schema.optionalKey(Schema.Union([Schema.Array(Schema.String), Schema.Null]).annotate({ "description": "Labels of the user's own, besides the 28 built-in ones." })), "fallback_expression": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The label an answer that names none falls back to, or empty for no\nsprite at all." })), "filterAvailable": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether the classifier may answer only with labels the character has\na sprite for." })), "llmPrompt": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The instruction the classifier answers, with `{{labels}}` where the\nlabels it may answer with go." })), "rerollIfSame": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether that draw never shows the sprite that is already up." })) }).annotate({ "description": "The expression settings, under the names SillyTavern's\n`extension_settings.expressions` gives them. An answer carries every one;\na change carries only the ones it changes.", "identifier": "expressions.Settings" })

export type Groups_Strategy = "natural" | "list" | "manual" | "pooled"

export const Groups_Strategy = Schema.Literals(["natural", "list", "manual", "pooled"]).annotate({ "description": "How a group picks who speaks next, `group_activation_strategy` in\nSillyTavern's `public/scripts/group-chats.js`.", "identifier": "groups.Strategy" })

export type Groups_Mode = "swap" | "append" | "append_disabled"

export const Groups_Mode = Schema.Literals(["swap", "append", "append_disabled"]).annotate({ "description": "How a group builds the prompt from its members' cards,\n`group_generation_mode` in SillyTavern's `public/scripts/group-chats.js`.", "identifier": "groups.Mode" })

export type Groups_Created = { readonly "activation_strategy"?: Groups_Strategy, readonly "allow_self_responses"?: boolean, readonly "auto_mode_delay"?: number | null, readonly "avatar_url"?: string | null, readonly "disabled_members"?: globalThis.ReadonlyArray<string>, readonly "fav"?: boolean | null, readonly "generation_mode"?: Groups_Mode, readonly "generation_mode_join_prefix"?: string, readonly "generation_mode_join_suffix"?: string, readonly "members"?: globalThis.ReadonlyArray<string>, readonly "name"?: string | null } & { readonly [x: string]: Schema.Json }

export const Groups_Created = Schema.StructWithRest(Schema.Struct({ "activation_strategy": Schema.optionalKey(Schema.suspend((): Schema.Codec<Groups_Strategy> => Groups_Strategy).annotate({ "default": "natural" })), "allow_self_responses": Schema.optionalKey(Schema.Boolean.annotate({ "description": "Whether a member may answer their own message.", "default": false })), "auto_mode_delay": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "Seconds between turns in auto mode; 5 when left out.", "default": null, "format": "int64" })), "avatar_url": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The group's own picture, left out of the file when there is none.", "default": null })), "disabled_members": Schema.optionalKey(Schema.Array(Schema.String).annotate({ "description": "The muted members, by card file.", "default": [] })), "fav": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Left out of the file when there is none.", "default": null })), "generation_mode": Schema.optionalKey(Schema.suspend((): Schema.Codec<Groups_Mode> => Groups_Mode).annotate({ "default": "swap" })), "generation_mode_join_prefix": Schema.optionalKey(Schema.String.annotate({ "default": "" })), "generation_mode_join_suffix": Schema.optionalKey(Schema.String.annotate({ "default": "" })), "members": Schema.optionalKey(Schema.Array(Schema.String).annotate({ "description": "The card files of the members, `Ada.png` and so on.", "default": [] })), "name": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "`New Group` when left out.", "default": null })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "What a new group is made with. Every field left out takes the default\nSillyTavern's `/api/groups/create` gives it, and the new group opens on a\nchat named after its id.", "identifier": "groups.Created" })

export type Groups_Edited = { readonly [x: string]: Schema.Json }

export const Groups_Edited = Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })).annotate({ "description": "A whole group to write, as SillyTavern's `/api/groups/edit` takes it: the\nobject replaces the file, so a key left out is a key dropped.", "identifier": "groups.Edited" })

export type Groups_Chat = { readonly "current": boolean, readonly "name": string, readonly "summary"?: Chats_Summary | null } & { readonly [x: string]: Schema.Json }

export const Groups_Chat = Schema.StructWithRest(Schema.Struct({ "current": Schema.Boolean.annotate({ "description": "Whether the group is on this chat." }), "name": Schema.String.annotate({ "description": "The file name without `.jsonl`, which every other route names the chat\nby." }), "summary": Schema.optionalKey(Schema.Union([Schema.suspend((): Schema.Codec<Chats_Summary> => Chats_Summary).annotate({ "description": "What the file holds, or nothing for a chat the group names whose file\nno save has written yet." }), Schema.Null], { mode: "oneOf" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One chat of a group.", "identifier": "groups.Chat" })

export type Groups_NewName = { readonly "name": string } & { readonly [x: string]: Schema.Json }

export const Groups_NewName = Schema.StructWithRest(Schema.Struct({ "name": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A new name for a group's chat.", "identifier": "groups.NewName" })

export type Reply_GroupAsked = { readonly "attachments"?: Attachments_Attached, readonly "kind"?: Reply_Kind, readonly "model"?: string | null, readonly "revision": string, readonly "text"?: string, readonly "auto"?: boolean, readonly "member"?: string | null } & { readonly [x: string]: Schema.Json }

export const Reply_GroupAsked = Schema.StructWithRest(Schema.Struct({ "attachments": Schema.optionalKey(Schema.suspend((): Schema.Codec<Attachments_Attached> => Attachments_Attached).annotate({ "description": "What the user's new message carries besides its text, for `send`." })), "kind": Schema.optionalKey(Reply_Kind), "model": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The model to ask, over the one the selected preset names." })), "revision": Schema.String.annotate({ "description": "The revision the chat was last read at." }), "text": Schema.optionalKey(Schema.String.annotate({ "description": "The user's new message, for `send`, where empty sends none; the\ninstruction, for `quiet`." })), "auto": Schema.optionalKey(Schema.Boolean.annotate({ "description": "Keeps asking for rounds, the group's `auto_mode_delay` seconds apart,\nuntil the reply is stopped, or its reader goes away and the round\nunder way ends." })), "member": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The member who answers, by card file, over the group's own choice." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A round of replies to ask a group for.", "identifier": "reply.GroupAsked" })

export type Reply_GroupEvent = { readonly "member": string, readonly "name": string, readonly "type": "speaker" } & { readonly [x: string]: Schema.Json } | { readonly "members": globalThis.ReadonlyArray<string>, readonly "revision": string, readonly "type": "round" } & { readonly [x: string]: Schema.Json } | { readonly "code": Code, readonly "message": string, readonly "type": "failed" } & { readonly [x: string]: Schema.Json }

export const Reply_GroupEvent = Schema.Union([Schema.StructWithRest(Schema.Struct({ "member": Schema.String.annotate({ "description": "The member's card file." }), "name": Schema.String, "type": Schema.Literal("speaker") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The `speaker` event: the member whose reply the next events carry." }), Schema.StructWithRest(Schema.Struct({ "members": Schema.Array(Schema.String).annotate({ "description": "The members who answered, by card file, in order." }), "revision": Schema.String, "type": Schema.Literal("round") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The `round` event: every member the round picked has answered." }), Schema.StructWithRest(Schema.Struct({ "code": Code, "message": Schema.String, "type": Schema.Literal("failed") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The reply could not go on, and the stream ends." })], { mode: "oneOf" }).annotate({ "description": "An event only a group's reply stream sends, as the event's data. Its\n`type` is the event's name.", "identifier": "reply.GroupEvent" })

export type Reply_GroupStreamed = Reply_Streamed | Reply_GroupEvent

export const Reply_GroupStreamed = Schema.Union([Reply_Streamed, Reply_GroupEvent], { mode: "oneOf" }).annotate({ "description": "One event of a group's reply stream, as the event's data. Its `type` is the event's name.", "identifier": "reply.GroupStreamed" })

export type Reply_GroupPrompt = { readonly "cached_until"?: number | null, readonly "exceeded"?: string | null, readonly "left_out": globalThis.ReadonlyArray<Reply_LeftOut>, readonly "lore": globalThis.ReadonlyArray<Reply_ShownLore>, readonly "lore_over_budget": boolean, readonly "max_context": number, readonly "messages": globalThis.ReadonlyArray<Reply_Shown>, readonly "model": string, readonly "stops": globalThis.ReadonlyArray<string>, readonly "text"?: string | null, readonly "tokens": number, readonly "member": string } & { readonly [x: string]: Schema.Json }

export const Reply_GroupPrompt = Schema.StructWithRest(Schema.Struct({ "cached_until": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "Index into `messages` of the deepest cache breakpoint, when caching marks\nthe prompt." })), "exceeded": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The preset prompt the budget ran out on, when it did. The prompt holds\nwhat fitted before it." })), "left_out": Schema.Array(Reply_LeftOut).annotate({ "description": "The attachments the prompt goes without, and why." }), "lore": Schema.Array(Reply_ShownLore).annotate({ "description": "The lorebook entries activated for this prompt." }), "lore_over_budget": Schema.Boolean.annotate({ "description": "Whether the world info token budget cut activation short." }), "max_context": Schema.Number.annotate({ "description": "The prompt budget in tokens for this turn (context window minus reply length)." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "messages": Schema.Array(Reply_Shown), "model": Schema.String, "stops": Schema.Array(Schema.String).annotate({ "description": "The strings a text completion stops at." }), "text": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The prompt of a text completion turn, as one string. `messages` is\nempty then." })), "tokens": Schema.Number.annotate({ "description": "What the prompt costs against the preset's budget." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "member": Schema.String.annotate({ "description": "The member, by card file." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The prompt one member of a group would be asked with.", "identifier": "reply.GroupPrompt" })

export type Status = "ok"

export const Status = Schema.Literal("ok").annotate({ "description": "How the server is doing. There is one answer: a server that is not up\nanswers nothing at all.", "identifier": "Status" })

export type Health = { readonly "status": Status } & { readonly [x: string]: Schema.Json }

export const Health = Schema.StructWithRest(Schema.Struct({ "status": Status }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The answer to a health check.", "identifier": "Health" })

export type Sd_Drawing = { readonly "id": string, readonly "name": string } & { readonly [x: string]: Schema.Json }

export const Sd_Drawing = Schema.StructWithRest(Schema.Struct({ "id": Schema.String.annotate({ "description": "The id a request names the model by." }), "name": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One model that answers with pictures.", "identifier": "sd.Drawing" })

export type Sd_DrawingModels = { readonly "models": globalThis.ReadonlyArray<Sd_Drawing> } & { readonly [x: string]: Schema.Json }

export const Sd_DrawingModels = Schema.StructWithRest(Schema.Struct({ "models": Schema.Array(Sd_Drawing) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The models that draw pictures.", "identifier": "sd.DrawingModels" })

export type Sd_Settings = { readonly "character_negative_prompts"?: { readonly [x: string]: Schema.Json } | null, readonly "character_prompts"?: { readonly [x: string]: Schema.Json } | null, readonly "command_visible"?: boolean | null, readonly "height"?: number | null, readonly "interactive_mode"?: boolean | null, readonly "minimal_prompt_processing"?: boolean | null, readonly "model"?: string | null, readonly "negative_prompt"?: string | null, readonly "prompt_prefix"?: string | null, readonly "prompts"?: { readonly [x: string]: Schema.Json } | null, readonly "snap"?: boolean | null, readonly "wand_visible"?: boolean | null, readonly "width"?: number | null }

export const Sd_Settings = Schema.Struct({ "character_negative_prompts": Schema.optionalKey(Schema.Union([Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })), Schema.Null]).annotate({ "description": "What to keep out of one character's pictures, by card file name." })), "character_prompts": Schema.optionalKey(Schema.Union([Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })), Schema.Null]).annotate({ "description": "What goes before the prompt for one character, by card file name." })), "command_visible": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "The same for one drawn with `/sd`." })), "height": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "format": "int32" })), "interactive_mode": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether a message that asks for a picture draws one by itself. taverne\ndoes not read messages for that, so it is kept for SillyTavern's sake." })), "minimal_prompt_processing": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether the model's prompt is left as it wrote it, bar the whitespace,\nrather than cut down to a comma-separated list." })), "model": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The OpenRouter model that draws, one of `GET /api/images/models`." })), "negative_prompt": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "What to keep out of every picture. OpenRouter's image generation takes\nno negative prompt, so it is kept beside the picture rather than sent." })), "prompt_prefix": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "What goes before every prompt. `{prompt}` in it is where the prompt\ngoes instead of after it." })), "prompts": Schema.optionalKey(Schema.Union([Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })), Schema.Null]).annotate({ "description": "The instruction each mode asks the model with, by the number\nSillyTavern's `generationMode` gives the mode, and `-1` for the text of\nthe message a picture goes into." })), "snap": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether the size is snapped to one the model knows. Kept for\nSillyTavern's sake; OpenRouter is sent a ratio, so it changes nothing." })), "wand_visible": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether a picture drawn from the composer menu is shown in the chat\nrather than hidden from the prompt." })), "width": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "The width the aspect ratio is worked out from. OpenRouter takes a\nratio rather than a size, so the pixels themselves are the model's to\nchoose.", "format": "int32" })) }).annotate({ "description": "The image generation settings, under the names SillyTavern's\n`extension_settings.sd` gives them. An answer carries every one taverne\nreads; a change carries only the ones it changes, and every other key of\nthe file, the backends out of scope among them, is left where it is.", "identifier": "sd.Settings" })

export type Keys_Listed = { readonly "active": boolean, readonly "hint": string, readonly "id": string, readonly "label": string } & { readonly [x: string]: Schema.Json }

export const Keys_Listed = Schema.StructWithRest(Schema.Struct({ "active": Schema.Boolean.annotate({ "description": "Whether this is the stored key in use." }), "hint": Schema.String.annotate({ "description": "The key masked as SillyTavern shows it, `*******abc`." }), "id": Schema.String.annotate({ "description": "The id to pick or remove the key by." }), "label": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One key `secrets.json` keeps for the provider, masked.", "identifier": "keys.Listed" })

export type Keys_Origin = "environment" | "stored"

export const Keys_Origin = Schema.Literals(["environment", "stored"]).annotate({ "description": "Where the key in use comes from.", "identifier": "keys.Origin" })

export type Keys_Provider = { readonly "hint"?: string | null, readonly "keys": globalThis.ReadonlyArray<Keys_Listed>, readonly "origin"?: Keys_Origin | null, readonly "provider": string } & { readonly [x: string]: Schema.Json }

export const Keys_Provider = Schema.StructWithRest(Schema.Struct({ "hint": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The key in use masked as SillyTavern shows it, `*******abc`, or nothing\nwhen there is none." })), "keys": Schema.Array(Keys_Listed).annotate({ "description": "Every key `secrets.json` keeps for the provider, in its order." }), "origin": Schema.optionalKey(Schema.Union([Schema.suspend((): Schema.Codec<Keys_Origin> => Keys_Origin).annotate({ "description": "Where the key in use comes from, or nothing when there is none." }), Schema.Null], { mode: "oneOf" })), "provider": Schema.String.annotate({ "description": "The provider, as SillyTavern names it: `openrouter`, `claude` ..." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The keys of one provider.", "identifier": "keys.Provider" })

export type Oauth_Exchange = { readonly "code": string, readonly "label"?: string | null, readonly "state": string } & { readonly [x: string]: Schema.Json }

export const Oauth_Exchange = Schema.StructWithRest(Schema.Struct({ "code": Schema.String.annotate({ "description": "The single-use authorization code OpenRouter appended to `callback_url`." }), "label": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "Optional label overriding the one chosen when starting the flow." })), "state": Schema.String.annotate({ "description": "The opaque state token OpenRouter echoed back from the start request." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Callback parameters returned by OpenRouter after user consent.", "identifier": "oauth.Exchange" })

export type Keys_Shown = { readonly "hint"?: string | null, readonly "keys": globalThis.ReadonlyArray<Keys_Listed>, readonly "origin"?: Keys_Origin | null } & { readonly [x: string]: Schema.Json }

export const Keys_Shown = Schema.StructWithRest(Schema.Struct({ "hint": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The key in use masked as SillyTavern shows it, `*******abc`, or nothing\nwhen there is none." })), "keys": Schema.Array(Keys_Listed).annotate({ "description": "Every key `secrets.json` keeps for the provider, in its order." }), "origin": Schema.optionalKey(Schema.Union([Schema.suspend((): Schema.Codec<Keys_Origin> => Keys_Origin).annotate({ "description": "Where the key in use comes from, or nothing when there is none." }), Schema.Null], { mode: "oneOf" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Which key is in use and which keys are kept, never a key itself.", "identifier": "keys.Shown" })

export type Oauth_Start = { readonly "callback_url": string, readonly "label"?: string | null } & { readonly [x: string]: Schema.Json }

export const Oauth_Start = Schema.StructWithRest(Schema.Struct({ "callback_url": Schema.String.annotate({ "description": "The settings URL on this origin where OpenRouter redirects back after\napproval, such as `http://localhost:8000/settings?section=connection`." }), "label": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "Optional label kept in SillyTavern's `secrets.json` for the minted key;\ndefaults to `OpenRouter OAuth`." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Parameters to begin an OpenRouter OAuth PKCE flow.", "identifier": "oauth.Start" })

export type Oauth_Started = { readonly "authorize_url": string } & { readonly [x: string]: Schema.Json }

export const Oauth_Started = Schema.StructWithRest(Schema.Struct({ "authorize_url": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The OpenRouter authorization URL to redirect the browser to.", "identifier": "oauth.Started" })

export type Keys_Given = { readonly "key": string, readonly "label"?: string | null } & { readonly [x: string]: Schema.Json }

export const Keys_Given = Schema.StructWithRest(Schema.Struct({ "key": Schema.String, "label": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The name SillyTavern's key list shows it by, `taverne` when left out." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A key to use from now on.", "identifier": "keys.Given" })

export type Media_External = { readonly "allowed": globalThis.ReadonlyArray<string>, readonly "forbid": boolean, readonly "forbidden": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Media_External = Schema.StructWithRest(Schema.Struct({ "allowed": Schema.Array(Schema.String).annotate({ "description": "The cards whose chats load external media whatever `forbid` says." }), "forbid": Schema.Boolean.annotate({ "description": "Whether external media is kept out of the chats of every card that does\nnot allow it for itself." }), "forbidden": Schema.Array(Schema.String).annotate({ "description": "The cards whose chats load none whatever `forbid` says." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Whether messages may load pictures, sound and video from another origin.\n\nThe cards are named by their file name without `.png`. A group that settles\nexternal media for itself keeps its entry in `settings.json` and is left out\nhere.", "identifier": "media.External" })

export type Media_Switch = { readonly "forbid": boolean }

export const Media_Switch = Schema.Struct({ "forbid": Schema.Boolean }).annotate({ "description": "Which way to throw the switch.", "identifier": "media.Switch" })

export type Media_Choice = "global" | "allowed" | "forbidden"

export const Media_Choice = Schema.Literals(["global", "allowed", "forbidden"]).annotate({ "description": "What a card settles about external media for itself, over the switch.", "identifier": "media.Choice" })

export type Media_Settling = { readonly "choice": Media_Choice }

export const Media_Settling = Schema.Struct({ "choice": Media_Choice }).annotate({ "description": "What one card settles.", "identifier": "media.Settling" })

export type Media_LookKind = "theme" | "written"

export const Media_LookKind = Schema.Literals(["theme", "written"]).annotate({ "description": "How the HTML a reply draws, such as a phone or a call screen, looks.", "identifier": "media.LookKind" })

export type Media_Look = { readonly "look": Media_LookKind, readonly "show_cost": boolean, readonly "show_internal_states": boolean, readonly "show_thinking": boolean }

export const Media_Look = Schema.Struct({ "look": Media_LookKind, "show_cost": Schema.Boolean.annotate({ "description": "Whether messages and the chat header show their USD cost." }), "show_internal_states": Schema.Boolean.annotate({ "description": "Whether `<internal_states>` tracker blocks appear below replies." }), "show_thinking": Schema.Boolean.annotate({ "description": "Whether model reasoning (\"thinking\") blocks appear above replies." }) }).annotate({ "description": "How replies and their metadata look, on every device.", "identifier": "media.Look" })

export type Media_LookChange = { readonly "look"?: Media_LookKind | null, readonly "show_cost"?: boolean | null, readonly "show_internal_states"?: boolean | null, readonly "show_thinking"?: boolean | null }

export const Media_LookChange = Schema.Struct({ "look": Schema.optionalKey(Schema.Union([Media_LookKind, Schema.Null], { mode: "oneOf" })), "show_cost": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null])), "show_internal_states": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null])), "show_thinking": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null])) }).annotate({ "description": "Partial update for reply display preferences.", "identifier": "media.LookChange" })

export type Models_Shown = { readonly "completion_price": number, readonly "context_length": number, readonly "id": string, readonly "inputs": globalThis.ReadonlyArray<string>, readonly "name": string, readonly "prompt_price": number } & { readonly [x: string]: Schema.Json }

export const Models_Shown = Schema.StructWithRest(Schema.Struct({ "completion_price": Schema.Number.annotate({ "description": "US dollars per reply token.", "format": "double" }).check(Schema.isFinite().annotate({ "expected": "a finite number" })), "context_length": Schema.Number.annotate({ "description": "How many tokens of prompt and reply together the model takes, 0 when\nthe provider does not say.", "format": "int32" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "id": Schema.String.annotate({ "description": "The id a request names the model by." }), "inputs": Schema.Array(Schema.String).annotate({ "description": "What the model takes besides text: `image`, `video` or `audio`." }), "name": Schema.String, "prompt_price": Schema.Number.annotate({ "description": "US dollars per prompt token.", "format": "double" }).check(Schema.isFinite().annotate({ "expected": "a finite number" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One model: what to name it in a request, what to show a person, and what it\ncosts.", "identifier": "models.Shown" })

export type Models_Listed = { readonly "models": globalThis.ReadonlyArray<Models_Shown> } & { readonly [x: string]: Schema.Json }

export const Models_Listed = Schema.StructWithRest(Schema.Struct({ "models": Schema.Array(Models_Shown) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The models a chat can be sent to.", "identifier": "models.Listed" })

export type Personas_Shown = { readonly "depth"?: number, readonly "description"?: string, readonly "lorebook"?: string, readonly "name"?: string, readonly "position"?: number, readonly "role"?: number, readonly "title"?: string, readonly "avatar": string } & { readonly [x: string]: Schema.Json }

export const Personas_Shown = Schema.StructWithRest(Schema.Struct({ "depth": Schema.optionalKey(Schema.Number.annotate({ "description": "How many messages from the end the description goes in at, for\nposition 4.", "default": 2, "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" }))), "description": Schema.optionalKey(Schema.String.annotate({ "description": "The text that goes in the prompt.", "default": "" })), "lorebook": Schema.optionalKey(Schema.String.annotate({ "description": "The name of the lorebook the persona brings, empty for none.", "default": "" })), "name": Schema.optionalKey(Schema.String.annotate({ "description": "The name the user writes under.", "default": "" })), "position": Schema.optionalKey(Schema.Number.annotate({ "description": "Where the description goes: 0 in the prompt, 1 after the character\ndefinition, 2 at the top of the author's note, 3 at the bottom of it,\n4 at `depth` messages from the end, 9 nowhere.", "default": 0, "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" }))), "role": Schema.optionalKey(Schema.Number.annotate({ "description": "Whose turn the description goes in as, for position 4: 0 system,\n1 user, 2 assistant.", "default": 0, "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" }))), "title": Schema.optionalKey(Schema.String.annotate({ "description": "What the user calls the persona in the UI, empty for none.", "default": "" })), "avatar": Schema.String.annotate({ "description": "The file name of the persona's picture in the `User Avatars` folder,\nwhich is also the key the settings hold the persona under." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A persona, and the picture file whose name the settings hold it under.", "identifier": "personas.Shown" })

export type Personas_Listed = { readonly "active"?: string | null, readonly "default"?: string | null, readonly "personas": globalThis.ReadonlyArray<Personas_Shown> } & { readonly [x: string]: Schema.Json }

export const Personas_Listed = Schema.StructWithRest(Schema.Struct({ "active": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The avatar of the persona SillyTavern has selected, `user_avatar`." })), "default": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The avatar of the persona a new chat is written with,\n`default_persona`." })), "personas": Schema.Array(Personas_Shown) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Every persona, with the two the settings single out.", "identifier": "personas.Listed" })

export type Personas_Picked = { readonly "avatar"?: string | null } & { readonly [x: string]: Schema.Json }

export const Personas_Picked = Schema.StructWithRest(Schema.Struct({ "avatar": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The avatar of a listed persona, or nothing to leave a new chat to the\nselected persona." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Which persona a new chat is written with.", "identifier": "personas.Picked" })

export type Personas_Fields = { readonly "depth"?: number, readonly "description"?: string, readonly "lorebook"?: string, readonly "name"?: string, readonly "position"?: number, readonly "role"?: number, readonly "title"?: string } & { readonly [x: string]: Schema.Json }

export const Personas_Fields = Schema.StructWithRest(Schema.Struct({ "depth": Schema.optionalKey(Schema.Number.annotate({ "description": "How many messages from the end the description goes in at, for\nposition 4.", "default": 2, "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" }))), "description": Schema.optionalKey(Schema.String.annotate({ "description": "The text that goes in the prompt.", "default": "" })), "lorebook": Schema.optionalKey(Schema.String.annotate({ "description": "The name of the lorebook the persona brings, empty for none.", "default": "" })), "name": Schema.optionalKey(Schema.String.annotate({ "description": "The name the user writes under.", "default": "" })), "position": Schema.optionalKey(Schema.Number.annotate({ "description": "Where the description goes: 0 in the prompt, 1 after the character\ndefinition, 2 at the top of the author's note, 3 at the bottom of it,\n4 at `depth` messages from the end, 9 nowhere.", "default": 0, "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" }))), "role": Schema.optionalKey(Schema.Number.annotate({ "description": "Whose turn the description goes in as, for position 4: 0 system,\n1 user, 2 assistant.", "default": 0, "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" }))), "title": Schema.optionalKey(Schema.String.annotate({ "description": "What the user calls the persona in the UI, empty for none.", "default": "" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "What a persona is, apart from which picture file names it. The numbers are\nthe ones SillyTavern's settings hold, so a number taverne knows no name for\nstill reads and writes unchanged.", "identifier": "personas.Fields" })

export type Presets_Listed = { readonly "active"?: string | null, readonly "names": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Presets_Listed = Schema.StructWithRest(Schema.Struct({ "active": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The name in `oai_settings.preset_settings_openai`, whether or not a\npreset of that name is there." })), "names": Schema.Array(Schema.String) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Every chat completion preset, and the one the settings have selected.", "identifier": "presets.Listed" })

export type Presets_Picked = { readonly "name": string } & { readonly [x: string]: Schema.Json }

export const Presets_Picked = Schema.StructWithRest(Schema.Struct({ "name": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Which preset the settings select.", "identifier": "presets.Picked" })

export type Presets_Entry = { readonly "enabled"?: boolean, readonly "identifier": string } & { readonly [x: string]: Schema.Json }

export const Presets_Entry = Schema.StructWithRest(Schema.Struct({ "enabled": Schema.optionalKey(Schema.Boolean), "identifier": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One entry of an order: which prompt, and whether it is on.", "identifier": "presets.Entry" })

export type Presets_Ordered = { readonly "order": globalThis.ReadonlyArray<Presets_Entry> } & { readonly [x: string]: Schema.Json }

export const Presets_Ordered = Schema.StructWithRest(Schema.Struct({ "order": Schema.Array(Presets_Entry) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The order the prompts go into the request in, and which of them are on.", "identifier": "presets.Ordered" })

export type Presets_Changed = { readonly "content"?: string, readonly "forbid_overrides"?: boolean, readonly "injection_depth"?: number, readonly "injection_order"?: number, readonly "injection_position"?: number, readonly "name"?: string, readonly "role"?: string } & { readonly [x: string]: Schema.Json }

export const Presets_Changed = Schema.StructWithRest(Schema.Struct({ "content": Schema.optionalKey(Schema.String.annotate({ "default": "" })), "forbid_overrides": Schema.optionalKey(Schema.Boolean.annotate({ "default": false })), "injection_depth": Schema.optionalKey(Schema.Number.annotate({ "default": 4, "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" }))), "injection_order": Schema.optionalKey(Schema.Number.annotate({ "default": 100, "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" }))), "injection_position": Schema.optionalKey(Schema.Number.annotate({ "description": "0 to leave the prompt where the order puts it, 1 to inject it\n`injection_depth` messages from the end of the chat.", "default": 0, "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" }))), "name": Schema.optionalKey(Schema.String.annotate({ "default": "" })), "role": Schema.optionalKey(Schema.String.annotate({ "description": "`system`, `user` or `assistant`.", "default": "system" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "What a client may change about one prompt of a preset. Every other key the\nprompt holds stays as the file had it, and so does whether the prompt is\non, which the order decides.", "identifier": "presets.Changed" })

export type Presets_Created = { readonly "identifier": string } & { readonly [x: string]: Schema.Json }

export const Presets_Created = Schema.StructWithRest(Schema.Struct({ "identifier": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The identifier of a prompt created in a preset.", "identifier": "presets.Created" })

export type Profiles_Mode = "cc" | "tc"

export const Profiles_Mode = Schema.Literals(["cc", "tc"]).annotate({ "description": "Which kind of API a profile connects to.", "identifier": "profiles.Mode" })

export type Profiles_Profile = { readonly "api"?: string | null, readonly "api-url"?: string | null, readonly "context"?: string | null, readonly "exclude"?: globalThis.ReadonlyArray<string>, readonly "id"?: string, readonly "instruct"?: string | null, readonly "instruct-state"?: string | null, readonly "mode"?: Profiles_Mode, readonly "model"?: string | null, readonly "name": string, readonly "preset"?: string | null, readonly "prompt-post-processing"?: string | null, readonly "proxy"?: string | null, readonly "reasoning-template"?: string | null, readonly "regex-preset"?: string | null, readonly "secret-id"?: string | null, readonly "start-reply-with"?: string | null, readonly "stop-strings"?: string | null, readonly "sysprompt"?: string | null, readonly "sysprompt-state"?: string | null, readonly "tokenizer"?: string | null } & { readonly [x: string]: Schema.Json }

export const Profiles_Profile = Schema.StructWithRest(Schema.Struct({ "api": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The provider: the `chat_completion_source` of a chat completion\nprofile, such as `openrouter` or `claude`; the server type of a text\ncompletion one, such as `vllm` or `koboldcpp`." })), "api-url": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The server's address, for a provider the user runs or picks." })), "context": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The context template, by name." })), "exclude": Schema.optionalKey(Schema.Array(Schema.String).annotate({ "description": "The settings the profile leaves out, by key." })), "id": Schema.optionalKey(Schema.String.annotate({ "description": "Given by the server when the profile is made." })), "instruct": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The instruct template, by name." })), "instruct-state": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "Whether instruct mode is on, `true` or `false`." })), "mode": Schema.optionalKey(Profiles_Mode), "model": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])), "name": Schema.String, "preset": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The chat completion or text completion preset, by name." })), "prompt-post-processing": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])), "proxy": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The reverse proxy preset, by name." })), "reasoning-template": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The reasoning template, by name." })), "regex-preset": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])), "secret-id": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The id of the provider's key in `secrets.json`, never the key." })), "start-reply-with": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])), "stop-strings": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The custom stopping strings, as the JSON list SillyTavern keeps them in." })), "sysprompt": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The system prompt, by name." })), "sysprompt-state": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "Whether the system prompt is used, `true` or `false`." })), "tokenizer": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A connection profile, as the connection manager writes it: a provider,\nmodel, preset and templates under one name. Each setting is the value of\nthe slash command it is named after, and one left out is not touched when\nthe profile is applied. A key this version of taverne does not know is kept\nas it was.", "identifier": "profiles.Profile" })

export type Profiles_Listed = { readonly "profiles": globalThis.ReadonlyArray<Profiles_Profile>, readonly "selected"?: string | null } & { readonly [x: string]: Schema.Json }

export const Profiles_Listed = Schema.StructWithRest(Schema.Struct({ "profiles": Schema.Array(Profiles_Profile), "selected": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The id of the profile applied last, if it is still there." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The connection profiles and which one was applied last.", "identifier": "profiles.Listed" })

export type Profiles_Captured = { readonly "mode"?: Profiles_Mode, readonly "name": string } & { readonly [x: string]: Schema.Json }

export const Profiles_Captured = Schema.StructWithRest(Schema.Struct({ "mode": Schema.optionalKey(Profiles_Mode), "name": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A profile to make from the connection the settings hold now.", "identifier": "profiles.Captured" })

export type Profiles_Applied = { readonly "profile": Profiles_Profile, readonly "skipped": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Profiles_Applied = Schema.StructWithRest(Schema.Struct({ "profile": Profiles_Profile, "skipped": Schema.Array(Schema.String).annotate({ "description": "The settings the profile names that were left as they were, and why:\na preset, template or key the data folder lacks, or a setting taverne\ndoes not switch yet." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A profile as applied.", "identifier": "profiles.Applied" })

export type Quick_replies_Listed = { readonly "names": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Quick_replies_Listed = Schema.StructWithRest(Schema.Struct({ "names": Schema.Array(Schema.String) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Every quick reply set of the `QuickReplies` folder.", "identifier": "quick_replies.Listed" })

export type Quick_replies_Renamed = { readonly "name": string } & { readonly [x: string]: Schema.Json }

export const Quick_replies_Renamed = Schema.StructWithRest(Schema.Struct({ "name": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The name to move a set to.", "identifier": "quick_replies.Renamed" })

export type Quick_replies_Switched = { readonly "is_combined": boolean, readonly "is_enabled": boolean, readonly "is_popout": boolean, readonly "show_popout_button": boolean } & { readonly [x: string]: Schema.Json }

export const Quick_replies_Switched = Schema.StructWithRest(Schema.Struct({ "is_combined": Schema.Boolean.annotate({ "description": "Whether every set's buttons share one row rather than a row each." }), "is_enabled": Schema.Boolean.annotate({ "description": "Whether the quick reply bar is shown at all." }), "is_popout": Schema.Boolean.annotate({ "description": "Whether the bar stands in a window of its own." }), "show_popout_button": Schema.Boolean.annotate({ "description": "Whether the button that opens that window is shown." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The switches of the quick reply bar.", "identifier": "quick_replies.Switched" })

export type Quick_replies_Setup = { readonly "sets": globalThis.ReadonlyArray<Quick_replies_Shown>, readonly "switches": Quick_replies_Switched } & { readonly [x: string]: Schema.Json }

export const Quick_replies_Setup = Schema.StructWithRest(Schema.Struct({ "sets": Schema.Array(Quick_replies_Shown).annotate({ "description": "The sets every chat shows, on top of the character's and the chat's own." }), "switches": Quick_replies_Switched }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The quick reply settings every chat starts from.", "identifier": "quick_replies.Setup" })

export type Display_SourceKind = "preset" | "card"

export const Display_SourceKind = Schema.Literals(["preset", "card"]).annotate({ "description": "Where bundled display scripts live when they are not allowed yet.", "identifier": "display.SourceKind" })

export type Display_AllowRequest = { readonly "allowed": boolean, readonly "api"?: string | null, readonly "kind": Display_SourceKind, readonly "name": string }

export const Display_AllowRequest = Schema.Struct({ "allowed": Schema.Boolean, "api": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "Required for a preset (`openai` or `textgenerationwebui`)." })), "kind": Display_SourceKind, "name": Schema.String.annotate({ "description": "Preset name or card stem without `.png`." }) }).annotate({ "description": "Allows or disallows a preset's or card's bundled regex scripts.", "identifier": "display.AllowRequest" })

export type Display_SourceSummary = { readonly "allowed": boolean, readonly "api"?: string | null, readonly "display_count": number, readonly "kind": Display_SourceKind, readonly "name": string } & { readonly [x: string]: Schema.Json }

export const Display_SourceSummary = Schema.StructWithRest(Schema.Struct({ "allowed": Schema.Boolean, "api": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])), "display_count": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "kind": Display_SourceKind, "name": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A bundled regex script source (active preset or allowed card) for the\nDisplay settings tab.", "identifier": "display.SourceSummary" })

export type Display_ManagedScript = { readonly "disabled": boolean, readonly "find": string, readonly "id": string, readonly "markdown_only": boolean, readonly "name": string, readonly "placement": globalThis.ReadonlyArray<number>, readonly "prompt_only": boolean, readonly "replace": string } & { readonly [x: string]: Schema.Json }

export const Display_ManagedScript = Schema.StructWithRest(Schema.Struct({ "disabled": Schema.Boolean, "find": Schema.String, "id": Schema.String, "markdown_only": Schema.Boolean, "name": Schema.String, "placement": Schema.Array(Schema.Number.annotate({ "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" }))), "prompt_only": Schema.Boolean, "replace": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One global regex script as the Display settings tab lists it.", "identifier": "display.ManagedScript" })

export type Display_Overview = { readonly "active_preset"?: Display_SourceSummary | null, readonly "allowed_cards": globalThis.ReadonlyArray<string>, readonly "global": globalThis.ReadonlyArray<Display_ManagedScript> } & { readonly [x: string]: Schema.Json }

export const Display_Overview = Schema.StructWithRest(Schema.Struct({ "active_preset": Schema.optionalKey(Schema.Union([Display_SourceSummary, Schema.Null], { mode: "oneOf" })), "allowed_cards": Schema.Array(Schema.String), "global": Schema.Array(Display_ManagedScript) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Everything the Display settings tab shows about regex scripts.", "identifier": "display.Overview" })

export type Display_Substitution = "none" | "raw" | "escaped"

export const Display_Substitution = Schema.Literals(["none", "raw", "escaped"]).annotate({ "description": "How a script's find pattern takes the macros in it.", "identifier": "display.Substitution" })

export type Display_Script = { readonly "find": string, readonly "id": string, readonly "max_depth"?: number | null, readonly "min_depth"?: number | null, readonly "name": string, readonly "placement": globalThis.ReadonlyArray<number>, readonly "replace": string, readonly "substitute": Display_Substitution, readonly "trim": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Display_Script = Schema.StructWithRest(Schema.Struct({ "find": Schema.String.annotate({ "description": "The pattern, as `/body/flags` or a bare body, in JavaScript syntax." }), "id": Schema.String.annotate({ "description": "The script's identifier." }), "max_depth": Schema.optionalKey(Schema.Union([Schema.Finite, Schema.Null]).annotate({ "description": "The deepest message it runs on.", "format": "double" })), "min_depth": Schema.optionalKey(Schema.Union([Schema.Finite, Schema.Null]).annotate({ "description": "The shallowest message it runs on, counted from the newest, which is 0.", "format": "double" })), "name": Schema.String.annotate({ "description": "The script's human-readable name." }), "placement": Schema.Array(Schema.Number.annotate({ "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" }))).annotate({ "description": "The places it runs at: 1 for what the user writes, 2 for what the\nmodel answers, 6 for reasoning." }), "replace": Schema.String.annotate({ "description": "What a match becomes: `$1`, `$<name>` and `{{match}}` stand for what\nwas matched." }), "substitute": Display_Substitution, "trim": Schema.Array(Schema.String).annotate({ "description": "Strings taken out of each group before it goes into the replacement." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A regex script that only changes how a message is shown, which the\nfrontend runs over a message before it renders it, as SillyTavern's\n`messageFormatting` runs `getRegexedString` with `isMarkdown`.", "identifier": "display.Script" })

export type Display_Unallowed = { readonly "api"?: string | null, readonly "count": number, readonly "kind": Display_SourceKind, readonly "name": string } & { readonly [x: string]: Schema.Json }

export const Display_Unallowed = Schema.StructWithRest(Schema.Struct({ "api": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The preset's API key (`openai` or `textgenerationwebui`), absent for a card." })), "count": Schema.Number.annotate({ "description": "How many enabled display scripts it carries." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "kind": Display_SourceKind, "name": Schema.String.annotate({ "description": "The preset's name or the card's stem without `.png`." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A preset or card that carries enabled display scripts which settings do\nnot currently allow to run.", "identifier": "display.Unallowed" })

export type Display_Scripts = { readonly "scripts": globalThis.ReadonlyArray<Display_Script>, readonly "unallowed": globalThis.ReadonlyArray<Display_Unallowed> } & { readonly [x: string]: Schema.Json }

export const Display_Scripts = Schema.StructWithRest(Schema.Struct({ "scripts": Schema.Array(Display_Script), "unallowed": Schema.Array(Display_Unallowed) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The display scripts a chat runs, in the order they run, and any bundled\ndisplay scripts currently kept off by the allowlist.", "identifier": "display.Scripts" })

export type Display_EditScript = { readonly "disabled"?: boolean, readonly "find": string, readonly "markdown_only"?: boolean, readonly "name": string, readonly "placement"?: globalThis.ReadonlyArray<number>, readonly "prompt_only"?: boolean, readonly "replace"?: string }

export const Display_EditScript = Schema.Struct({ "disabled": Schema.optionalKey(Schema.Boolean), "find": Schema.String, "markdown_only": Schema.optionalKey(Schema.Boolean), "name": Schema.String, "placement": Schema.optionalKey(Schema.Array(Schema.Number.annotate({ "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })))), "prompt_only": Schema.optionalKey(Schema.Boolean), "replace": Schema.optionalKey(Schema.String) }).annotate({ "description": "Payload for creating or editing a global regex script.", "identifier": "display.EditScript" })

export type Display_ToggleScript = { readonly "disabled": boolean }

export const Display_ToggleScript = Schema.Struct({ "disabled": Schema.Boolean }).annotate({ "description": "Turns a global regex script on or off.", "identifier": "display.ToggleScript" })

export type Script_Named = { readonly "kind": string, readonly "name": string, readonly "required": boolean, readonly "values": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Script_Named = Schema.StructWithRest(Schema.Struct({ "kind": Schema.String.annotate({ "description": "What it takes: `text`, `number`, `bool`, `list`, `dictionary`,\n`var_name` or `closure`." }), "name": Schema.String.annotate({ "description": "The argument's name, which a command input completes with its `=`." }), "required": Schema.Boolean.annotate({ "description": "Whether a call has to write it." }), "values": Schema.Array(Schema.String).annotate({ "description": "The values it takes, for an argument that takes a fixed set, and empty\nfor one that takes any value." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A `key=value` argument a command reads.", "identifier": "script.Named" })

export type Script_Listed = { readonly "command": string, readonly "name": string, readonly "named": globalThis.ReadonlyArray<Script_Named>, readonly "takes_text": boolean } & { readonly [x: string]: Schema.Json }

export const Script_Listed = Schema.StructWithRest(Schema.Struct({ "command": Schema.String.annotate({ "description": "The name the command is registered under, which is `name` itself\nunless this one is an alias of it." }), "name": Schema.String.annotate({ "description": "The name as a script writes it, without its `/`." }), "named": Schema.Array(Script_Named).annotate({ "description": "Its `key=value` arguments, in the order the command declares them." }), "takes_text": Schema.Boolean.annotate({ "description": "Whether the command reads an unnamed argument of its own." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One name a script can call, and what the command under it reads.", "identifier": "script.Listed" })

export type Speech_Spoken = { readonly "text": string, readonly "voice"?: string | null }

export const Speech_Spoken = Schema.Struct({ "text": Schema.String, "voice": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])) }).annotate({ "description": "Request to synthesize spoken audio on the server.", "identifier": "speech.Spoken" })

export type Speech_OpenAi = { readonly "model"?: string | null, readonly "provider_endpoint"?: string | null, readonly "voiceMap"?: { readonly [x: string]: string } | null }

export const Speech_OpenAi = Schema.Struct({ "model": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "Speech model id, e.g. `tts-1` or `kokoro`." })), "provider_endpoint": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "Full speech endpoint URL, e.g. `https://api.openai.com/v1/audio/speech`." })), "voiceMap": Schema.optionalKey(Schema.Union([Schema.Record(Schema.String, Schema.String).check(Schema.isPropertyNames(Schema.String).annotate({ "expected": "an object with property names matching the schema" })), Schema.Null]).annotate({ "description": "Per-character voice mapping (`[Default Voice]` sets the default voice)." })) }).annotate({ "description": "Settings for an OpenAI-compatible `/audio/speech` TTS server, stored under\nSillyTavern's `OpenAI Compatible` provider key using only its `defaultSettings`\nfields (`provider_endpoint`, `model`, `voiceMap`).", "identifier": "speech.OpenAi" })

export type Speech_System = { readonly "pitch"?: number | null, readonly "rate"?: number | null, readonly "voiceMap"?: { readonly [x: string]: string } | null }

export const Speech_System = Schema.Struct({ "pitch": Schema.optionalKey(Schema.Union([Schema.Finite, Schema.Null]).annotate({ "description": "How high, from 0 to 2.", "format": "double" })), "rate": Schema.optionalKey(Schema.Union([Schema.Finite, Schema.Null]).annotate({ "description": "How fast, from 0.1 to 2.", "format": "double" })), "voiceMap": Schema.optionalKey(Schema.Union([Schema.Record(Schema.String, Schema.String).check(Schema.isPropertyNames(Schema.String).annotate({ "expected": "an object with property names matching the schema" })), Schema.Null]).annotate({ "description": "The voice that reads for each character, by the name the browser lists\nit under. `[Default Voice]` sends a character to whatever the voice of\nthat name is, and `disabled` keeps it quiet. A change carries the whole\nmap, so a character can be taken out of it." })) }).annotate({ "description": "The `System` provider's settings: which of the browser's voices reads for\nwhom, and how fast and how high.", "identifier": "speech.System" })

export type Speech_Settings = { readonly "OpenAI Compatible"?: Speech_OpenAi | null, readonly "System"?: Speech_System | null, readonly "auto_generation"?: boolean | null, readonly "currentProvider"?: string | null, readonly "enabled"?: boolean | null, readonly "narrate_dialogues_only"?: boolean | null, readonly "narrate_quoted_only"?: boolean | null, readonly "narrate_translated_only"?: boolean | null, readonly "narrate_user"?: boolean | null, readonly "pass_asterisks"?: boolean | null, readonly "skip_codeblocks"?: boolean | null, readonly "skip_tags"?: boolean | null }

export const Speech_Settings = Schema.Struct({ "OpenAI Compatible": Schema.optionalKey(Schema.Union([Schema.suspend((): Schema.Codec<Speech_OpenAi> => Speech_OpenAi).annotate({ "description": "OpenAI-compatible server-side speech settings (OpenAI, Kokoro-FastAPI, Speaches, etc.)." }), Schema.Null], { mode: "oneOf" })), "System": Schema.optionalKey(Schema.Union([Schema.suspend((): Schema.Codec<Speech_System> => Speech_System).annotate({ "description": "What the browser's own voices are set up with." }), Schema.Null], { mode: "oneOf" })), "auto_generation": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether each reply is read aloud as it arrives." })), "currentProvider": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "Which provider speaks: `System`, the browser's own voices, or\n`OpenAI Compatible`, the server `POST /api/speech` asks." })), "enabled": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether the chat offers to speak at all." })), "narrate_dialogues_only": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether what stands between asterisks is dropped rather than read." })), "narrate_quoted_only": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether only what stands inside quotes is read." })), "narrate_translated_only": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether a message that carries a translation is read in that\ntranslation." })), "narrate_user": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether what the user sends is read aloud too." })), "pass_asterisks": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether the asterisks are left in the text rather than taken out." })), "skip_codeblocks": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether a fenced code block is dropped." })), "skip_tags": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether a tag and everything between it and its close is dropped." })) }).annotate({ "description": "The speech settings, under the names SillyTavern's `extension_settings.tts`\ngives them. An answer carries every one; a change carries only the ones it\nchanges, and keys taverne knows nothing about, other providers' among\nthem, stay in the file as they are.", "identifier": "speech.Settings" })

export type Stats_Usage = { readonly "chat_size"?: number | null, readonly "date_first_chat"?: number | null, readonly "date_last_chat"?: number | null, readonly "non_user_msg_count"?: number | null, readonly "non_user_word_count"?: number | null, readonly "total_gen_time"?: number | null, readonly "total_swipe_count"?: number | null, readonly "user_msg_count"?: number | null, readonly "user_word_count"?: number | null } & { readonly [x: string]: Schema.Json }

export const Stats_Usage = Schema.StructWithRest(Schema.Struct({ "chat_size": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "The bytes of every chat file together.", "format": "int64" })), "date_first_chat": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "When the user first wrote, in milliseconds since the Unix epoch;\n`253402300799999`, the last moment of the year 9999, before that.", "format": "int64" })), "date_last_chat": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "The last change of the newest chat, in milliseconds since the Unix\nepoch; `0` without chats.", "format": "int64" })), "non_user_msg_count": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "The other messages, each swipe counted as a message.", "format": "int64" })), "non_user_word_count": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "format": "int64" })), "total_gen_time": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "Milliseconds spent generating the character's messages and swipes.", "format": "int64" })), "total_swipe_count": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "format": "int64" })), "user_msg_count": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "The user's messages, each swipe counted as a message.", "format": "int64" })), "user_word_count": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "format": "int64" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "How much one character was chatted with. A count is `null` where\nSillyTavern's own tally of it came to no number.", "identifier": "stats.Usage" })

export type Stats_Shown = { readonly "characters": { readonly [x: string]: Stats_Usage }, readonly "timestamp"?: number | null } & { readonly [x: string]: Schema.Json }

export const Stats_Shown = Schema.StructWithRest(Schema.Struct({ "characters": Schema.Record(Schema.String, Stats_Usage).annotate({ "description": "By the stem of the character's card." }).check(Schema.isPropertyNames(Schema.String).annotate({ "expected": "an object with property names matching the schema" })), "timestamp": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "When the stats were last worked out or changed, in milliseconds since\nthe Unix epoch.", "format": "int64" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The usage of every character.", "identifier": "stats.Shown" })

export type Summary_Settings = { readonly "SkipWIAN"?: boolean | null, readonly "depth"?: number | null, readonly "memoryFrozen"?: boolean | null, readonly "overrideResponseLength"?: number | null, readonly "position"?: number | null, readonly "prompt"?: string | null, readonly "promptForceWords"?: number | null, readonly "promptInterval"?: number | null, readonly "promptWords"?: number | null, readonly "role"?: number | null, readonly "scan"?: boolean | null, readonly "source"?: string | null, readonly "template"?: string | null }

export const Summary_Settings = Schema.Struct({ "SkipWIAN": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "The summary prompt goes without the world info entries at a depth." })), "depth": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "format": "int64" })), "memoryFrozen": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "No new summaries, though the last one still goes in." })), "overrideResponseLength": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "The reply length the summary is asked with; 0 for the preset's.", "format": "int64" })), "position": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "-1 nowhere, 0 below the main prompt, 2 above it, 1 in the chat at\n`depth`.", "format": "int64" })), "prompt": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The instruction, `{{words}}` in it standing for `promptWords`." })), "promptForceWords": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "How many words call for a new summary; 0 never does.", "format": "int64" })), "promptInterval": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "How many messages call for a new summary; 0 makes none unasked.", "format": "int64" })), "promptWords": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "How long the summary should be, in words.", "format": "int64" })), "role": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "0 system, 1 user, 2 assistant.", "format": "int64" })), "scan": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null])), "source": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "`main` summarises with the chat's own model after a reply; `extras`,\nSillyTavern's default, and `webllm` summarise nothing here." })), "template": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The text the summary goes in at `{{summary}}`." })) }).annotate({ "description": "The summary settings, under the names SillyTavern's\n`extension_settings.memory` gives them. An answer carries every one; a\nchange carries only the ones it changes.", "identifier": "summary.Settings" })

export type Tags_Folder = "none" | "open" | "closed"

export const Tags_Folder = Schema.Literals(["none", "open", "closed"]).annotate({ "description": "What a tag does in the character list when it is a folder.", "identifier": "tags.Folder" })

export type Tags_Shown = { readonly "characters": globalThis.ReadonlyArray<string>, readonly "color": string, readonly "color2": string, readonly "create_date"?: number | null, readonly "folder": Tags_Folder, readonly "groups": globalThis.ReadonlyArray<string>, readonly "hidden_on_card": boolean, readonly "id": string, readonly "name": string, readonly "sort_order"?: number | null } & { readonly [x: string]: Schema.Json }

export const Tags_Shown = Schema.StructWithRest(Schema.Struct({ "characters": Schema.Array(Schema.String).annotate({ "description": "The stems of the characters that carry it." }), "color": Schema.String.annotate({ "description": "The background colour, as CSS; empty for the default." }), "color2": Schema.String.annotate({ "description": "The text colour, as CSS; empty for the default." }), "create_date": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "When the tag was made, in milliseconds since the Unix epoch.", "format": "int64" })), "folder": Tags_Folder, "groups": Schema.Array(Schema.String).annotate({ "description": "The ids of the groups that carry it." }), "hidden_on_card": Schema.Boolean.annotate({ "description": "Whether the tag stays off the character's card in the UI." }), "id": Schema.String.annotate({ "description": "The id the characters and groups carry the tag by." }), "name": Schema.String, "sort_order": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "The tag's place in a sorted tag list; none puts it after those with\none.", "format": "int64" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A tag, and who carries it.", "identifier": "tags.Shown" })

export type Tags_New = { readonly "name": string } & { readonly [x: string]: Schema.Json }

export const Tags_New = Schema.StructWithRest(Schema.Struct({ "name": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The name of a new tag.", "identifier": "tags.New" })

export type Tags_Changed = { readonly "color"?: string | null, readonly "color2"?: string | null, readonly "folder"?: Tags_Folder | null, readonly "hidden_on_card"?: boolean | null, readonly "name"?: string | null, readonly "sort_order"?: number | null } & { readonly [x: string]: Schema.Json }

export const Tags_Changed = Schema.StructWithRest(Schema.Struct({ "color": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "default": null })), "color2": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "default": null })), "folder": Schema.optionalKey(Schema.Union([Tags_Folder, Schema.Null], { mode: "oneOf" }).annotate({ "default": null })), "hidden_on_card": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "default": null })), "name": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "default": null })), "sort_order": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "default": null, "format": "int64" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The changes to make to a tag; a field left out stays as it is.", "identifier": "tags.Changed" })

export type Tags_Members = { readonly "characters"?: globalThis.ReadonlyArray<string>, readonly "groups"?: globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Tags_Members = Schema.StructWithRest(Schema.Struct({ "characters": Schema.optionalKey(Schema.Array(Schema.String).annotate({ "description": "Stems of characters.", "default": [] })), "groups": Schema.optionalKey(Schema.Array(Schema.String).annotate({ "description": "Ids of groups.", "default": [] })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The characters and groups a tag goes on or comes off, all at once.", "identifier": "tags.Members" })

export type Translate_Wanted = { readonly "from"?: string | null, readonly "text": string, readonly "to"?: string | null } & { readonly [x: string]: Schema.Json }

export const Translate_Wanted = Schema.StructWithRest(Schema.Struct({ "from": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The language the text is in, or nothing to leave it to the service." })), "text": Schema.String, "to": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The language to translate into, `target_language` when left out." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A text to translate.", "identifier": "translate.Wanted" })

export type Translate_Text = { readonly "text": string } & { readonly [x: string]: Schema.Json }

export const Translate_Text = Schema.StructWithRest(Schema.Struct({ "text": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A translation.", "identifier": "translate.Text" })

export type Translate_Keys = { readonly "deepl"?: string | null, readonly "libre"?: string | null, readonly "libre_url"?: string | null } & { readonly [x: string]: Schema.Json }

export const Translate_Keys = Schema.StructWithRest(Schema.Struct({ "deepl": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The DeepL key, masked, or nothing when there is none." })), "libre": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The LibreTranslate key, masked, or nothing when the server asks for\nnone." })), "libre_url": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The LibreTranslate server's URL, which is no secret and shows whole." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "What the backends are reached with, each key masked as SillyTavern shows\nit, never a key itself.", "identifier": "translate.Keys" })

export type Translate_Given = { readonly "value": string } & { readonly [x: string]: Schema.Json }

export const Translate_Given = Schema.StructWithRest(Schema.Struct({ "value": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A value to keep in `secrets.json` from now on.", "identifier": "translate.Given" })

export type Translate_Settings = { readonly "auto_mode"?: string | null, readonly "deepl_endpoint"?: string | null, readonly "internal_language"?: string | null, readonly "provider"?: string | null, readonly "target_language"?: string | null }

export const Translate_Settings = Schema.Struct({ "auto_mode": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "What is translated without being asked: `none`, `responses`, `inputs`\nor `both`." })), "deepl_endpoint": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "Which DeepL API answers: `free` or `pro`." })), "internal_language": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "What the user's own text is translated into before the model sees it." })), "provider": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "Who translates: `google`, `libre` or `deepl`. SillyTavern's other\nproviders are kept in the file and answer `bad_request` when a\ntranslation is asked for." })), "target_language": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "What a message is translated into." })) }).annotate({ "description": "The translation settings, under the names SillyTavern's\n`extension_settings.translate` gives them. An answer carries every one; a\nchange carries only the ones it changes.", "identifier": "translate.Settings" })

export type Vectors_Settings = { readonly "alt_endpoint_url"?: string | null, readonly "chunk_count_db"?: number | null, readonly "chunk_size_db"?: number | null, readonly "depth"?: number | null, readonly "enabled_chats"?: boolean | null, readonly "enabled_files"?: boolean | null, readonly "enabled_for_all"?: boolean | null, readonly "enabled_world_info"?: boolean | null, readonly "file_depth_db"?: number | null, readonly "file_depth_role_db"?: number | null, readonly "file_position_db"?: number | null, readonly "file_template_db"?: string | null, readonly "force_chunk_delimiter"?: string | null, readonly "insert"?: number | null, readonly "keep_hidden"?: boolean | null, readonly "max_entries"?: number | null, readonly "message_chunk_size"?: number | null, readonly "only_custom_boundary"?: boolean | null, readonly "openai_model"?: string | null, readonly "openrouter_model"?: string | null, readonly "overlap_percent_db"?: number | null, readonly "position"?: number | null, readonly "protect"?: number | null, readonly "query"?: number | null, readonly "score_threshold"?: number | null, readonly "size_threshold_db"?: number | null, readonly "source"?: string | null, readonly "template"?: string | null, readonly "use_alt_endpoint"?: boolean | null, readonly "vllm_model"?: string | null }

export const Vectors_Settings = Schema.Struct({ "alt_endpoint_url": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The vLLM server's root, and OpenAI's when `use_alt_endpoint` is on." })), "chunk_count_db": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "How many chunks a turn brings in at most, over every file.", "format": "int64" })), "chunk_size_db": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "format": "int64" })), "depth": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "format": "int64" })), "enabled_chats": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Chat memory: old messages brought back by meaning." })), "enabled_files": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "The Data Bank: its files' chunks brought in by meaning." })), "enabled_for_all": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether every entry is weighed, not only the marked ones." })), "enabled_world_info": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Lorebook entries marked vectorized, activated by meaning." })), "file_depth_db": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "format": "int64" })), "file_depth_role_db": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "0 system, 1 user, 2 assistant.", "format": "int64" })), "file_position_db": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "format": "int64" })), "file_template_db": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])), "force_chunk_delimiter": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "A delimiter chunks are cut at before any other." })), "insert": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "How many messages a turn brings back at most.", "format": "int64" })), "keep_hidden": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether hidden messages may be brought back too." })), "max_entries": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "How many entries a turn activates at most.", "format": "int64" })), "message_chunk_size": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "How long a chunk of a message is, in characters, or 0 for whole.", "format": "int64" })), "only_custom_boundary": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null]).annotate({ "description": "Whether chunks are cut at `force_chunk_delimiter` and nowhere else." })), "openai_model": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])), "openrouter_model": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])), "overlap_percent_db": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "format": "int64" })), "position": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "0 below the main prompt, 2 above it, 1 in the chat at `depth`.", "format": "int64" })), "protect": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "How many of the newest messages are never brought back.", "format": "int64" })), "query": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "How many of the newest messages a query is made of.", "format": "int64" })), "score_threshold": Schema.optionalKey(Schema.Union([Schema.Finite, Schema.Null]).annotate({ "description": "How close, from 0 to 1, a file chunk or an entry has to come.", "format": "double" })), "size_threshold_db": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "A file this many kilobytes or smaller is one chunk.", "format": "int64" })), "source": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "Who embeds: `openrouter`, `openai` or `vllm`. SillyTavern's default,\n`transformers`, runs inside its own server, so taverne embeds nothing\nwith it." })), "template": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The text the messages go into, at `{{text}}`." })), "use_alt_endpoint": Schema.optionalKey(Schema.Union([Schema.Boolean, Schema.Null])), "vllm_model": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])) }).annotate({ "description": "The vector storage settings, under the names SillyTavern's\n`extension_settings.vectors` gives them. An answer carries every one; a\nchange carries only the ones it changes.", "identifier": "vectors.Settings" })

export type ImportReport = { readonly "bytes": number, readonly "imported": number, readonly "skipped": number } & { readonly [x: string]: Schema.Json }

export const ImportReport = Schema.StructWithRest(Schema.Struct({ "bytes": Schema.Number.annotate({ "description": "Total uncompressed bytes written across all imported files.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "imported": Schema.Number.annotate({ "description": "Files written into the user folder." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "skipped": Schema.Number.annotate({ "description": "Non-directory archive entries skipped (`secrets.json`, hidden files,\nmacOS resource forks, symlinks, or paths outside SillyTavern's user\nfolders)." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Summary of what [`import_zip`] wrote into `default-user` and what it\nskipped.", "identifier": "ImportReport" })

export type Worlds_Listed = { readonly "global": globalThis.ReadonlyArray<string>, readonly "names": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Worlds_Listed = Schema.StructWithRest(Schema.Struct({ "global": Schema.Array(Schema.String).annotate({ "description": "The names in `world_info.globalSelect`, whether or not a file of each\nname is there." }), "names": Schema.Array(Schema.String) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Every lorebook of the `worlds` folder, and the ones picked for every chat.", "identifier": "worlds.Listed" })

export type Worlds_Global = { readonly "names": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Worlds_Global = Schema.StructWithRest(Schema.Struct({ "names": Schema.Array(Schema.String) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Which lorebooks every chat draws on.", "identifier": "worlds.Global" })

export type Worlds_Settings = { readonly "budget_cap": number, readonly "budget_percent": number, readonly "case_sensitive": boolean, readonly "character_strategy": number, readonly "include_names": boolean, readonly "match_whole_words": boolean, readonly "max_recursion_steps": number, readonly "min_activations": number, readonly "min_activations_depth_max": number, readonly "recursive": boolean, readonly "scan_depth": number, readonly "use_group_scoring": boolean } & { readonly [x: string]: Schema.Json }

export const Worlds_Settings = Schema.StructWithRest(Schema.Struct({ "budget_cap": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "budget_percent": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "case_sensitive": Schema.Boolean, "character_strategy": Schema.Number.annotate({ "description": "`0` evenly, `1` character first, `2` global first.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "include_names": Schema.Boolean, "match_whole_words": Schema.Boolean, "max_recursion_steps": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "min_activations": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "min_activations_depth_max": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "recursive": Schema.Boolean, "scan_depth": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "use_group_scoring": Schema.Boolean }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Global World Info scan, budget, and ordering settings.", "identifier": "worlds.Settings" })

export type Worlds_Renamed = { readonly "name": string } & { readonly [x: string]: Schema.Json }

export const Worlds_Renamed = Schema.StructWithRest(Schema.Struct({ "name": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A new name for a lorebook.", "identifier": "worlds.Renamed" })

export type Worlds_Named = { readonly "name": string } & { readonly [x: string]: Schema.Json }

export const Worlds_Named = Schema.StructWithRest(Schema.Struct({ "name": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The sanitized name a renamed lorebook landed under.", "identifier": "worlds.Named" })

export type AskAssistantRequestJson = Assistant_Asked

export const AskAssistantRequestJson = Assistant_Asked

export type AskAssistant200Sse = Assistant_Streamed

export const AskAssistant200Sse = Assistant_Streamed

export type AskAssistant400 = Failure

export const AskAssistant400 = Failure

export type ApplyAssistantChangeRequestJson = Assistant_Chosen

export const ApplyAssistantChangeRequestJson = Assistant_Chosen

export type ApplyAssistantChange200 = Assistant_Applied

export const ApplyAssistantChange200 = Assistant_Applied

export type ApplyAssistantChange400 = Failure

export const ApplyAssistantChange400 = Failure

export type ApplyAssistantChange404 = Failure

export const ApplyAssistantChange404 = Failure

export type ApplyAssistantChange409 = Failure

export const ApplyAssistantChange409 = Failure

export type ReadAssistantConversationParams = { readonly "scope"?: string }

export const ReadAssistantConversationParams = Schema.Struct({ "scope": Schema.optionalKey(Schema.String) })

export type ReadAssistantConversation200 = Assistant_Conversation

export const ReadAssistantConversation200 = Assistant_Conversation

export type SaveAssistantConversationParams = { readonly "scope"?: string }

export const SaveAssistantConversationParams = Schema.Struct({ "scope": Schema.optionalKey(Schema.String) })

export type SaveAssistantConversationRequestJson = Assistant_Saved

export const SaveAssistantConversationRequestJson = Assistant_Saved

export type SaveAssistantConversation200 = Assistant_Conversation

export const SaveAssistantConversation200 = Assistant_Conversation

export type SaveAssistantConversation409 = Failure

export const SaveAssistantConversation409 = Failure

export type ListBackgrounds200 = globalThis.ReadonlyArray<string>

export const ListBackgrounds200 = Schema.Array(Schema.String)

export type ReadBackgroundParams = { readonly "v"?: string }

export const ReadBackgroundParams = Schema.Struct({ "v": Schema.optionalKey(Schema.String) })

export type ReadBackgroundPathParams = { readonly "name": string }

export const ReadBackgroundPathParams = Schema.Struct({ "name": Schema.String })

export type ReadBackground404 = Failure

export const ReadBackground404 = Failure

export type UploadBackgroundPathParams = { readonly "name": string }

export const UploadBackgroundPathParams = Schema.Struct({ "name": Schema.String })

export type UploadBackground200 = Backgrounds_Named

export const UploadBackground200 = Backgrounds_Named

export type UploadBackground400 = Failure

export const UploadBackground400 = Failure

export type DeleteBackgroundPathParams = { readonly "name": string }

export const DeleteBackgroundPathParams = Schema.Struct({ "name": Schema.String })

export type DeleteBackground404 = Failure

export const DeleteBackground404 = Failure

export type RenameBackgroundPathParams = { readonly "name": string }

export const RenameBackgroundPathParams = Schema.Struct({ "name": Schema.String })

export type RenameBackgroundRequestJson = Backgrounds_Named

export const RenameBackgroundRequestJson = Backgrounds_Named

export type RenameBackground200 = Backgrounds_Named

export const RenameBackground200 = Backgrounds_Named

export type RenameBackground400 = Failure

export const RenameBackground400 = Failure

export type RenameBackground404 = Failure

export const RenameBackground404 = Failure

export type RenameBackground409 = Failure

export const RenameBackground409 = Failure

export type ReadBackgroundThumbnailParams = { readonly "v"?: string }

export const ReadBackgroundThumbnailParams = Schema.Struct({ "v": Schema.optionalKey(Schema.String) })

export type ReadBackgroundThumbnailPathParams = { readonly "name": string }

export const ReadBackgroundThumbnailPathParams = Schema.Struct({ "name": Schema.String })

export type ReadBackgroundThumbnail404 = Failure

export const ReadBackgroundThumbnail404 = Failure

export type ShowCachingSettings200 = Caching_Settings

export const ShowCachingSettings200 = Caching_Settings

export type ChangeCachingSettingsRequestJson = Caching_Change

export const ChangeCachingSettingsRequestJson = Caching_Change

export type ChangeCachingSettings200 = Caching_Settings

export const ChangeCachingSettings200 = Caching_Settings

export type ChangeCachingSettings400 = Failure

export const ChangeCachingSettings400 = Failure

export type CaptionPictureRequestJson = Caption_Asked

export const CaptionPictureRequestJson = Caption_Asked

export type CaptionPicture200 = Caption_Captioned

export const CaptionPicture200 = Caption_Captioned

export type CaptionPicture400 = Failure

export const CaptionPicture400 = Failure

export type CaptionPicture502 = Failure

export const CaptionPicture502 = Failure

export type ShowCaptionSettings200 = Caption_Settings

export const ShowCaptionSettings200 = Caption_Settings

export type ChangeCaptionSettingsRequestJson = Caption_Settings

export const ChangeCaptionSettingsRequestJson = Caption_Settings

export type ChangeCaptionSettings200 = Caption_Settings

export const ChangeCaptionSettings200 = Caption_Settings

export type ChangeCaptionSettings400 = Failure

export const ChangeCaptionSettings400 = Failure

export type ListCharactersParams = { readonly "search"?: string, readonly "tag"?: string, readonly "tag_id"?: string, readonly "favourite"?: boolean, readonly "sort"?: "name" | "created" | "modified" | "favourite", readonly "direction"?: "asc" | "desc", readonly "offset"?: number, readonly "limit"?: number }

export const ListCharactersParams = Schema.Struct({ "search": Schema.optionalKey(Schema.String), "tag": Schema.optionalKey(Schema.String), "tag_id": Schema.optionalKey(Schema.String), "favourite": Schema.optionalKey(Schema.Boolean), "sort": Schema.optionalKey(Schema.Literals(["name", "created", "modified", "favourite"]).annotate({ "description": "What the list is ordered by." })), "direction": Schema.optionalKey(Schema.Literals(["asc", "desc"]).annotate({ "description": "Which way the list runs." })), "offset": Schema.optionalKey(Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))), "limit": Schema.optionalKey(Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))) })

export type ListCharacters200 = Characters_Listed

export const ListCharacters200 = Characters_Listed

export type ListCharacters400 = Failure

export const ListCharacters400 = Failure

export type CreateCharacterRequestJson = { readonly [x: string]: Schema.Json }

export const CreateCharacterRequestJson = Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })).check(Schema.isPropertyNames(Schema.String).annotate({ "expected": "an object with property names matching the schema" }))

export type CreateCharacter201 = Characters_Shown

export const CreateCharacter201 = Characters_Shown

export type CreateCharacter400 = Failure

export const CreateCharacter400 = Failure

export type DeleteCharactersRequestJson = Characters_Doomed

export const DeleteCharactersRequestJson = Characters_Doomed

export type DeleteCharacters404 = Failure

export const DeleteCharacters404 = Failure

export type ImportCharacter201 = Characters_Shown

export const ImportCharacter201 = Characters_Shown

export type ImportCharacter400 = Failure

export const ImportCharacter400 = Failure

export type ImportCharacterUrlRequestJson = Characters_Linked

export const ImportCharacterUrlRequestJson = Characters_Linked

export type ImportCharacterUrl201 = Characters_Shown

export const ImportCharacterUrl201 = Characters_Shown

export type ImportCharacterUrl400 = Failure

export const ImportCharacterUrl400 = Failure

export type ImportCharacterUrl502 = Failure

export const ImportCharacterUrl502 = Failure

export type ReadCharacterPathParams = { readonly "card": string }

export const ReadCharacterPathParams = Schema.Struct({ "card": Schema.String })

export type ReadCharacter200 = Characters_Shown

export const ReadCharacter200 = Characters_Shown

export type ReadCharacter404 = Failure

export const ReadCharacter404 = Failure

export type DeleteCharacterParams = { readonly "chats"?: boolean }

export const DeleteCharacterParams = Schema.Struct({ "chats": Schema.optionalKey(Schema.Boolean) })

export type DeleteCharacterPathParams = { readonly "card": string }

export const DeleteCharacterPathParams = Schema.Struct({ "card": Schema.String })

export type DeleteCharacter404 = Failure

export const DeleteCharacter404 = Failure

export type ChangeCharacterPathParams = { readonly "card": string }

export const ChangeCharacterPathParams = Schema.Struct({ "card": Schema.String })

export type ChangeCharacterRequestJson = { readonly [x: string]: Schema.Json }

export const ChangeCharacterRequestJson = Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })).check(Schema.isPropertyNames(Schema.String).annotate({ "expected": "an object with property names matching the schema" }))

export type ChangeCharacter200 = Characters_Shown

export const ChangeCharacter200 = Characters_Shown

export type ChangeCharacter400 = Failure

export const ChangeCharacter400 = Failure

export type ChangeCharacter404 = Failure

export const ChangeCharacter404 = Failure

export type ListBackupsPathParams = { readonly "card": string }

export const ListBackupsPathParams = Schema.Struct({ "card": Schema.String })

export type ListBackups200 = globalThis.ReadonlyArray<Chats_Backup>

export const ListBackups200 = Schema.Array(Chats_Backup)

export type RestoreBackupPathParams = { readonly "card": string, readonly "backup": string }

export const RestoreBackupPathParams = Schema.Struct({ "card": Schema.String, "backup": Schema.String })

export type RestoreBackupRequestJson = Chats_Restored

export const RestoreBackupRequestJson = Chats_Restored

export type RestoreBackup201 = Chats_Named

export const RestoreBackup201 = Chats_Named

export type RestoreBackup404 = Failure

export const RestoreBackup404 = Failure

export type ListChatsPathParams = { readonly "card": string }

export const ListChatsPathParams = Schema.Struct({ "card": Schema.String })

export type ListChats200 = globalThis.ReadonlyArray<Chats_Summary>

export const ListChats200 = Schema.Array(Chats_Summary)

export type CreateChatPathParams = { readonly "card": string }

export const CreateChatPathParams = Schema.Struct({ "card": Schema.String })

export type CreateChatRequestJson = Chats_Started

export const CreateChatRequestJson = Chats_Started

export type CreateChat201 = Chats_Named

export const CreateChat201 = Chats_Named

export type CreateChat400 = Failure

export const CreateChat400 = Failure

export type CreateChat404 = Failure

export const CreateChat404 = Failure

export type ReadChatParams = { readonly "before"?: number, readonly "limit"?: number }

export const ReadChatParams = Schema.Struct({ "before": Schema.optionalKey(Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))), "limit": Schema.optionalKey(Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))) })

export type ReadChatPathParams = { readonly "card": string, readonly "chat": string }

export const ReadChatPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type ReadChat200 = Chats_Page

export const ReadChat200 = Chats_Page

export type ReadChat404 = Failure

export const ReadChat404 = Failure

export type DeleteChatParams = { readonly "revision": string }

export const DeleteChatParams = Schema.Struct({ "revision": Schema.String })

export type DeleteChatPathParams = { readonly "card": string, readonly "chat": string }

export const DeleteChatPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type DeleteChat404 = Failure

export const DeleteChat404 = Failure

export type DeleteChat409 = Failure

export const DeleteChat409 = Failure

export type LockChatBackgroundPathParams = { readonly "card": string, readonly "chat": string }

export const LockChatBackgroundPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type LockChatBackgroundRequestJson = Chats_Background

export const LockChatBackgroundRequestJson = Chats_Background

export type LockChatBackground404 = Failure

export const LockChatBackground404 = Failure

export type ListChatDataBankPathParams = { readonly "card": string, readonly "chat": string }

export const ListChatDataBankPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type ListChatDataBank200 = globalThis.ReadonlyArray<Data_bank_Listed>

export const ListChatDataBank200 = Schema.Array(Data_bank_Listed)

export type ListChatDataBank404 = Failure

export const ListChatDataBank404 = Failure

export type AddChatDataBankPathParams = { readonly "card": string, readonly "chat": string }

export const AddChatDataBankPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type AddChatDataBankRequestJson = Data_bank_File

export const AddChatDataBankRequestJson = Data_bank_File

export type AddChatDataBank200 = globalThis.ReadonlyArray<Data_bank_Listed>

export const AddChatDataBank200 = Schema.Array(Data_bank_Listed)

export type AddChatDataBank400 = Failure

export const AddChatDataBank400 = Failure

export type AddChatDataBank404 = Failure

export const AddChatDataBank404 = Failure

export type RemoveChatDataBankParams = { readonly "url": string }

export const RemoveChatDataBankParams = Schema.Struct({ "url": Schema.String })

export type RemoveChatDataBankPathParams = { readonly "card": string, readonly "chat": string }

export const RemoveChatDataBankPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type RemoveChatDataBank404 = Failure

export const RemoveChatDataBank404 = Failure

export type ExportChatParams = { readonly "format"?: "txt" | "jsonl" }

export const ExportChatParams = Schema.Struct({ "format": Schema.optionalKey(Schema.Literals(["txt", "jsonl"]).annotate({ "description": "The form an export takes." })) })

export type ExportChatPathParams = { readonly "card": string, readonly "chat": string }

export const ExportChatPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type ExportChat404 = Failure

export const ExportChat404 = Failure

export type ClassifyExpressionPathParams = { readonly "card": string, readonly "chat": string }

export const ClassifyExpressionPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type ClassifyExpressionRequestJson = Expressions_Asked

export const ClassifyExpressionRequestJson = Expressions_Asked

export type ClassifyExpression200 = Expressions_Classified

export const ClassifyExpression200 = Expressions_Classified

export type ClassifyExpression400 = Failure

export const ClassifyExpression400 = Failure

export type ClassifyExpression404 = Failure

export const ClassifyExpression404 = Failure

export type ConvertChatToGroupPathParams = { readonly "card": string, readonly "chat": string }

export const ConvertChatToGroupPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type ConvertChatToGroup201 = Groups_Group

export const ConvertChatToGroup201 = Groups_Group

export type ConvertChatToGroup404 = Failure

export const ConvertChatToGroup404 = Failure

export type DrawImagePathParams = { readonly "card": string, readonly "chat": string }

export const DrawImagePathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type DrawImageRequestJson = Sd_Asked

export const DrawImageRequestJson = Sd_Asked

export type DrawImage201 = Sd_Drawn

export const DrawImage201 = Sd_Drawn

export type DrawImage400 = Failure

export const DrawImage400 = Failure

export type DrawImage404 = Failure

export const DrawImage404 = Failure

export type DrawImage502 = Failure

export const DrawImage502 = Failure

export type AppendMessagePathParams = { readonly "card": string, readonly "chat": string }

export const AppendMessagePathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type AppendMessageRequestJson = Chats_Posted

export const AppendMessageRequestJson = Chats_Posted

export type AppendMessage201 = Chats_Added

export const AppendMessage201 = Chats_Added

export type AppendMessage400 = Failure

export const AppendMessage400 = Failure

export type AppendMessage404 = Failure

export const AppendMessage404 = Failure

export type AppendMessage409 = Failure

export const AppendMessage409 = Failure

export type EditMessagePathParams = { readonly "card": string, readonly "chat": string, readonly "index": number }

export const EditMessagePathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String, "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) })

export type EditMessageRequestJson = Chats_Edited

export const EditMessageRequestJson = Chats_Edited

export type EditMessage200 = Chats_Changed

export const EditMessage200 = Chats_Changed

export type EditMessage404 = Failure

export const EditMessage404 = Failure

export type EditMessage409 = Failure

export const EditMessage409 = Failure

export type DeleteMessageParams = { readonly "revision": string, readonly "from"?: boolean }

export const DeleteMessageParams = Schema.Struct({ "revision": Schema.String, "from": Schema.optionalKey(Schema.Boolean) })

export type DeleteMessagePathParams = { readonly "card": string, readonly "chat": string, readonly "index": number }

export const DeleteMessagePathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String, "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) })

export type DeleteMessage200 = Chats_Changed

export const DeleteMessage200 = Chats_Changed

export type DeleteMessage404 = Failure

export const DeleteMessage404 = Failure

export type DeleteMessage409 = Failure

export const DeleteMessage409 = Failure

export type BranchChatPathParams = { readonly "card": string, readonly "chat": string, readonly "index": number }

export const BranchChatPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String, "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) })

export type BranchChatRequestJson = Chats_Branched

export const BranchChatRequestJson = Chats_Branched

export type BranchChat201 = Chats_Copied

export const BranchChat201 = Chats_Copied

export type BranchChat400 = Failure

export const BranchChat400 = Failure

export type BranchChat404 = Failure

export const BranchChat404 = Failure

export type BranchChat409 = Failure

export const BranchChat409 = Failure

export type CheckpointChatPathParams = { readonly "card": string, readonly "chat": string, readonly "index": number }

export const CheckpointChatPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String, "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) })

export type CheckpointChatRequestJson = Chats_Checkpointed

export const CheckpointChatRequestJson = Chats_Checkpointed

export type CheckpointChat201 = Chats_Copied

export const CheckpointChat201 = Chats_Copied

export type CheckpointChat400 = Failure

export const CheckpointChat400 = Failure

export type CheckpointChat404 = Failure

export const CheckpointChat404 = Failure

export type CheckpointChat409 = Failure

export const CheckpointChat409 = Failure

export type HideMessagePathParams = { readonly "card": string, readonly "chat": string, readonly "index": number }

export const HideMessagePathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String, "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) })

export type HideMessageRequestJson = Chats_Hidden

export const HideMessageRequestJson = Chats_Hidden

export type HideMessage200 = Chats_Changed

export const HideMessage200 = Chats_Changed

export type HideMessage404 = Failure

export const HideMessage404 = Failure

export type HideMessage409 = Failure

export const HideMessage409 = Failure

export type PickSwipePathParams = { readonly "card": string, readonly "chat": string, readonly "index": number }

export const PickSwipePathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String, "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) })

export type PickSwipeRequestJson = Chats_Picked

export const PickSwipeRequestJson = Chats_Picked

export type PickSwipe200 = Chats_Changed

export const PickSwipe200 = Chats_Changed

export type PickSwipe400 = Failure

export const PickSwipe400 = Failure

export type PickSwipe404 = Failure

export const PickSwipe404 = Failure

export type PickSwipe409 = Failure

export const PickSwipe409 = Failure

export type AddSwipePathParams = { readonly "card": string, readonly "chat": string, readonly "index": number }

export const AddSwipePathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String, "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) })

export type AddSwipeRequestJson = Chats_Swiped

export const AddSwipeRequestJson = Chats_Swiped

export type AddSwipe201 = Chats_Added

export const AddSwipe201 = Chats_Added

export type AddSwipe400 = Failure

export const AddSwipe400 = Failure

export type AddSwipe404 = Failure

export const AddSwipe404 = Failure

export type AddSwipe409 = Failure

export const AddSwipe409 = Failure

export type TranslateMessagePathParams = { readonly "card": string, readonly "chat": string, readonly "index": number }

export const TranslateMessagePathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String, "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) })

export type TranslateMessageRequestJson = Translate_Wished

export const TranslateMessageRequestJson = Translate_Wished

export type TranslateMessage200 = Translate_Translated

export const TranslateMessage200 = Translate_Translated

export type TranslateMessage400 = Failure

export const TranslateMessage400 = Failure

export type TranslateMessage404 = Failure

export const TranslateMessage404 = Failure

export type TranslateMessage409 = Failure

export const TranslateMessage409 = Failure

export type TranslateMessage502 = Failure

export const TranslateMessage502 = Failure

export type ClearMessageTranslationParams = { readonly "revision": string }

export const ClearMessageTranslationParams = Schema.Struct({ "revision": Schema.String })

export type ClearMessageTranslationPathParams = { readonly "card": string, readonly "chat": string, readonly "index": number }

export const ClearMessageTranslationPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String, "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) })

export type ClearMessageTranslation200 = Translate_Translated

export const ClearMessageTranslation200 = Translate_Translated

export type ClearMessageTranslation404 = Failure

export const ClearMessageTranslation404 = Failure

export type ClearMessageTranslation409 = Failure

export const ClearMessageTranslation409 = Failure

export type RenameChatPathParams = { readonly "card": string, readonly "chat": string }

export const RenameChatPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type RenameChatRequestJson = Chats_Renamed

export const RenameChatRequestJson = Chats_Renamed

export type RenameChat200 = Chats_Named

export const RenameChat200 = Chats_Named

export type RenameChat400 = Failure

export const RenameChat400 = Failure

export type RenameChat404 = Failure

export const RenameChat404 = Failure

export type RenameChat409 = Failure

export const RenameChat409 = Failure

export type SetChatNotePathParams = { readonly "card": string, readonly "chat": string }

export const SetChatNotePathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type SetChatNoteRequestJson = Chats_Noted

export const SetChatNoteRequestJson = Chats_Noted

export type SetChatNote200 = Chats_Changed

export const SetChatNote200 = Chats_Changed

export type SetChatNote404 = Failure

export const SetChatNote404 = Failure

export type SetChatNote409 = Failure

export const SetChatNote409 = Failure

export type ChatOpenedPathParams = { readonly "card": string, readonly "chat": string }

export const ChatOpenedPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type ChatOpened200 = Script_Opened

export const ChatOpened200 = Script_Opened

export type ChatOpened404 = Failure

export const ChatOpened404 = Failure

export type LockChatPersonaPathParams = { readonly "card": string, readonly "chat": string }

export const LockChatPersonaPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type LockChatPersonaRequestJson = Chats_Locked

export const LockChatPersonaRequestJson = Chats_Locked

export type LockChatPersona404 = Failure

export const LockChatPersona404 = Failure

export type ReadChatQuickRepliesPathParams = { readonly "card": string, readonly "chat": string }

export const ReadChatQuickRepliesPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type ReadChatQuickReplies200 = Quick_replies_Picked

export const ReadChatQuickReplies200 = Quick_replies_Picked

export type ReadChatQuickReplies404 = Failure

export const ReadChatQuickReplies404 = Failure

export type PickChatQuickRepliesPathParams = { readonly "card": string, readonly "chat": string }

export const PickChatQuickRepliesPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type PickChatQuickRepliesRequestJson = Quick_replies_Picked

export const PickChatQuickRepliesRequestJson = Quick_replies_Picked

export type PickChatQuickReplies404 = Failure

export const PickChatQuickReplies404 = Failure

export type ReplyPathParams = { readonly "card": string, readonly "chat": string }

export const ReplyPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type ReplyRequestJson = Reply_Asked

export const ReplyRequestJson = Reply_Asked

export type Reply200Sse = Reply_Streamed

export const Reply200Sse = Reply_Streamed

export type Reply400 = Failure

export const Reply400 = Failure

export type Reply404 = Failure

export const Reply404 = Failure

export type Reply409 = Failure

export const Reply409 = Failure

export type StopReplyPathParams = { readonly "card": string, readonly "chat": string }

export const StopReplyPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type StopReply404 = Failure

export const StopReply404 = Failure

export type ReplyPromptPathParams = { readonly "card": string, readonly "chat": string }

export const ReplyPromptPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type ReplyPromptRequestJson = Reply_Asked

export const ReplyPromptRequestJson = Reply_Asked

export type ReplyPrompt200 = Reply_Prompt

export const ReplyPrompt200 = Reply_Prompt

export type ReplyPrompt400 = Failure

export const ReplyPrompt400 = Failure

export type ReplyPrompt404 = Failure

export const ReplyPrompt404 = Failure

export type ReplyPrompt409 = Failure

export const ReplyPrompt409 = Failure

export type RunScriptPathParams = { readonly "card": string, readonly "chat": string }

export const RunScriptPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type RunScriptRequestJson = Script_Asked

export const RunScriptRequestJson = Script_Asked

export type RunScript200Sse = Script_Streamed

export const RunScript200Sse = Script_Streamed

export type RunScript404 = Failure

export const RunScript404 = Failure

export type RunScript409 = Failure

export const RunScript409 = Failure

export type AnswerScriptEffectPathParams = { readonly "card": string, readonly "chat": string, readonly "ticket": number }

export const AnswerScriptEffectPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String, "ticket": Schema.Number.annotate({ "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) })

export type AnswerScriptEffectRequestJson = Script_Answered

export const AnswerScriptEffectRequestJson = Script_Answered

export type AnswerScriptEffect404 = Failure

export const AnswerScriptEffect404 = Failure

export type ShowSummaryPathParams = { readonly "card": string, readonly "chat": string }

export const ShowSummaryPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type ShowSummary200 = Summary_Shown

export const ShowSummary200 = Summary_Shown

export type ShowSummary404 = Failure

export const ShowSummary404 = Failure

export type WriteSummaryPathParams = { readonly "card": string, readonly "chat": string }

export const WriteSummaryPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type WriteSummaryRequestJson = Summary_Written

export const WriteSummaryRequestJson = Summary_Written

export type WriteSummary200 = Summary_Shown

export const WriteSummary200 = Summary_Shown

export type WriteSummary404 = Failure

export const WriteSummary404 = Failure

export type WriteSummary409 = Failure

export const WriteSummary409 = Failure

export type SummarizeParams = { readonly "model"?: string }

export const SummarizeParams = Schema.Struct({ "model": Schema.optionalKey(Schema.String) })

export type SummarizePathParams = { readonly "card": string, readonly "chat": string }

export const SummarizePathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type Summarize200 = Summary_Shown

export const Summarize200 = Summary_Shown

export type Summarize400 = Failure

export const Summarize400 = Failure

export type Summarize404 = Failure

export const Summarize404 = Failure

export type Summarize409 = Failure

export const Summarize409 = Failure

export type RestoreSummaryParams = { readonly "revision": string }

export const RestoreSummaryParams = Schema.Struct({ "revision": Schema.String })

export type RestoreSummaryPathParams = { readonly "card": string, readonly "chat": string }

export const RestoreSummaryPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type RestoreSummary200 = Summary_Shown

export const RestoreSummary200 = Summary_Shown

export type RestoreSummary404 = Failure

export const RestoreSummary404 = Failure

export type RestoreSummary409 = Failure

export const RestoreSummary409 = Failure

export type LinkChatWorldPathParams = { readonly "card": string, readonly "chat": string }

export const LinkChatWorldPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type LinkChatWorldRequestJson = Chats_Linked

export const LinkChatWorldRequestJson = Chats_Linked

export type LinkChatWorld404 = Failure

export const LinkChatWorld404 = Failure

export type ListCharacterDataBankPathParams = { readonly "card": string }

export const ListCharacterDataBankPathParams = Schema.Struct({ "card": Schema.String })

export type ListCharacterDataBank200 = globalThis.ReadonlyArray<Data_bank_Listed>

export const ListCharacterDataBank200 = Schema.Array(Data_bank_Listed)

export type ListCharacterDataBank404 = Failure

export const ListCharacterDataBank404 = Failure

export type AddCharacterDataBankPathParams = { readonly "card": string }

export const AddCharacterDataBankPathParams = Schema.Struct({ "card": Schema.String })

export type AddCharacterDataBankRequestJson = Data_bank_File

export const AddCharacterDataBankRequestJson = Data_bank_File

export type AddCharacterDataBank200 = globalThis.ReadonlyArray<Data_bank_Listed>

export const AddCharacterDataBank200 = Schema.Array(Data_bank_Listed)

export type AddCharacterDataBank400 = Failure

export const AddCharacterDataBank400 = Failure

export type AddCharacterDataBank404 = Failure

export const AddCharacterDataBank404 = Failure

export type RemoveCharacterDataBankParams = { readonly "url": string }

export const RemoveCharacterDataBankParams = Schema.Struct({ "url": Schema.String })

export type RemoveCharacterDataBankPathParams = { readonly "card": string }

export const RemoveCharacterDataBankPathParams = Schema.Struct({ "card": Schema.String })

export type RemoveCharacterDataBank404 = Failure

export const RemoveCharacterDataBank404 = Failure

export type DuplicateCharacterPathParams = { readonly "card": string }

export const DuplicateCharacterPathParams = Schema.Struct({ "card": Schema.String })

export type DuplicateCharacter201 = Characters_Shown

export const DuplicateCharacter201 = Characters_Shown

export type DuplicateCharacter404 = Failure

export const DuplicateCharacter404 = Failure

export type ExportCharacterParams = { readonly "format"?: "png" | "json" }

export const ExportCharacterParams = Schema.Struct({ "format": Schema.optionalKey(Schema.Literals(["png", "json"]).annotate({ "description": "What [`export`] hands out." })) })

export type ExportCharacterPathParams = { readonly "card": string }

export const ExportCharacterPathParams = Schema.Struct({ "card": Schema.String })

export type ExportCharacter200 = { readonly [x: string]: Schema.Json }

export const ExportCharacter200 = Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))

export type ExportCharacter400 = Failure

export const ExportCharacter400 = Failure

export type ExportCharacter404 = Failure

export const ExportCharacter404 = Failure

export type ImportChatPathParams = { readonly "card": string }

export const ImportChatPathParams = Schema.Struct({ "card": Schema.String })

export type ImportChatRequestJson = string

export const ImportChatRequestJson = Schema.String

export type ImportChat201 = Chats_Imported

export const ImportChat201 = Chats_Imported

export type ImportChat400 = Failure

export const ImportChat400 = Failure

export type ImportChat404 = Failure

export const ImportChat404 = Failure

export type ReadPictureParams = { readonly "v"?: string }

export const ReadPictureParams = Schema.Struct({ "v": Schema.optionalKey(Schema.String) })

export type ReadPicturePathParams = { readonly "card": string }

export const ReadPicturePathParams = Schema.Struct({ "card": Schema.String })

export type ReadPicture404 = Failure

export const ReadPicture404 = Failure

export type ReplacePictureParams = { readonly "x"?: number, readonly "y"?: number, readonly "width"?: number, readonly "height"?: number, readonly "resize"?: boolean }

export const ReplacePictureParams = Schema.Struct({ "x": Schema.optionalKey(Schema.Number.annotate({ "format": "int32" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))), "y": Schema.optionalKey(Schema.Number.annotate({ "format": "int32" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))), "width": Schema.optionalKey(Schema.Number.annotate({ "format": "int32" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))), "height": Schema.optionalKey(Schema.Number.annotate({ "format": "int32" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))), "resize": Schema.optionalKey(Schema.Boolean) })

export type ReplacePicturePathParams = { readonly "card": string }

export const ReplacePicturePathParams = Schema.Struct({ "card": Schema.String })

export type ReplacePicture400 = Failure

export const ReplacePicture400 = Failure

export type ReplacePicture404 = Failure

export const ReplacePicture404 = Failure

export type ReadPortraitParams = { readonly "v"?: string }

export const ReadPortraitParams = Schema.Struct({ "v": Schema.optionalKey(Schema.String) })

export type ReadPortraitPathParams = { readonly "card": string }

export const ReadPortraitPathParams = Schema.Struct({ "card": Schema.String })

export type ReadPortrait404 = Failure

export const ReadPortrait404 = Failure

export type ReadCharacterQuickRepliesPathParams = { readonly "card": string }

export const ReadCharacterQuickRepliesPathParams = Schema.Struct({ "card": Schema.String })

export type ReadCharacterQuickReplies200 = Quick_replies_Picked

export const ReadCharacterQuickReplies200 = Quick_replies_Picked

export type PickCharacterQuickRepliesPathParams = { readonly "card": string }

export const PickCharacterQuickRepliesPathParams = Schema.Struct({ "card": Schema.String })

export type PickCharacterQuickRepliesRequestJson = Quick_replies_Picked

export const PickCharacterQuickRepliesRequestJson = Quick_replies_Picked

export type RenameCharacterPathParams = { readonly "card": string }

export const RenameCharacterPathParams = Schema.Struct({ "card": Schema.String })

export type RenameCharacterRequestJson = Characters_Renamed

export const RenameCharacterRequestJson = Characters_Renamed

export type RenameCharacter200 = Characters_Shown

export const RenameCharacter200 = Characters_Shown

export type RenameCharacter400 = Failure

export const RenameCharacter400 = Failure

export type RenameCharacter404 = Failure

export const RenameCharacter404 = Failure

export type ListSpritesPathParams = { readonly "card": string }

export const ListSpritesPathParams = Schema.Struct({ "card": Schema.String })

export type ListSprites200 = globalThis.ReadonlyArray<Expressions_Sprite>

export const ListSprites200 = Schema.Array(Expressions_Sprite)

export type ListSprites404 = Failure

export const ListSprites404 = Failure

export type UploadSpritePackPathParams = { readonly "card": string }

export const UploadSpritePackPathParams = Schema.Struct({ "card": Schema.String })

export type UploadSpritePack200 = globalThis.ReadonlyArray<Expressions_Sprite>

export const UploadSpritePack200 = Schema.Array(Expressions_Sprite)

export type UploadSpritePack400 = Failure

export const UploadSpritePack400 = Failure

export type UploadSpritePack404 = Failure

export const UploadSpritePack404 = Failure

export type ReadSpritePathParams = { readonly "card": string, readonly "sprite": string }

export const ReadSpritePathParams = Schema.Struct({ "card": Schema.String, "sprite": Schema.String })

export type ReadSprite404 = Failure

export const ReadSprite404 = Failure

export type UploadSpritePathParams = { readonly "card": string, readonly "sprite": string }

export const UploadSpritePathParams = Schema.Struct({ "card": Schema.String, "sprite": Schema.String })

export type UploadSprite200 = Expressions_Sprite

export const UploadSprite200 = Expressions_Sprite

export type UploadSprite400 = Failure

export const UploadSprite400 = Failure

export type UploadSprite404 = Failure

export const UploadSprite404 = Failure

export type DeleteSpritePathParams = { readonly "card": string, readonly "sprite": string }

export const DeleteSpritePathParams = Schema.Struct({ "card": Schema.String, "sprite": Schema.String })

export type DeleteSprite404 = Failure

export const DeleteSprite404 = Failure

export type ReadThumbnailParams = { readonly "v"?: string }

export const ReadThumbnailParams = Schema.Struct({ "v": Schema.optionalKey(Schema.String) })

export type ReadThumbnailPathParams = { readonly "card": string }

export const ReadThumbnailPathParams = Schema.Struct({ "card": Schema.String })

export type ReadThumbnail404 = Failure

export const ReadThumbnail404 = Failure

export type LinkCharacterWorldPathParams = { readonly "card": string }

export const LinkCharacterWorldPathParams = Schema.Struct({ "card": Schema.String })

export type LinkCharacterWorldRequestJson = Worlds_Linked

export const LinkCharacterWorldRequestJson = Worlds_Linked

export type LinkCharacterWorld404 = Failure

export const LinkCharacterWorld404 = Failure

export type SaveCharacterWorldPathParams = { readonly "card": string }

export const SaveCharacterWorldPathParams = Schema.Struct({ "card": Schema.String })

export type SaveCharacterWorld200 = Characters_Shown

export const SaveCharacterWorld200 = Characters_Shown

export type SaveCharacterWorld400 = Failure

export const SaveCharacterWorld400 = Failure

export type SaveCharacterWorld404 = Failure

export const SaveCharacterWorld404 = Failure

export type ListCharacterWorldsPathParams = { readonly "card": string }

export const ListCharacterWorldsPathParams = Schema.Struct({ "card": Schema.String })

export type ListCharacterWorlds200 = Worlds_CharacterBooks

export const ListCharacterWorlds200 = Worlds_CharacterBooks

export type ListCharacterWorlds404 = Failure

export const ListCharacterWorlds404 = Failure

export type SetCharacterWorldsPathParams = { readonly "card": string }

export const SetCharacterWorldsPathParams = Schema.Struct({ "card": Schema.String })

export type SetCharacterWorldsRequestJson = Worlds_CharacterBooks

export const SetCharacterWorldsRequestJson = Worlds_CharacterBooks

export type SetCharacterWorlds404 = Failure

export const SetCharacterWorlds404 = Failure

export type RecentChatsParams = { readonly "limit"?: number }

export const RecentChatsParams = Schema.Struct({ "limit": Schema.optionalKey(Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))) })

export type RecentChats200 = globalThis.ReadonlyArray<Chats_RecentChat>

export const RecentChats200 = Schema.Array(Chats_RecentChat)

export type SearchChatsParams = { readonly "q": string, readonly "limit"?: number, readonly "card"?: string, readonly "group"?: string, readonly "chat"?: string }

export const SearchChatsParams = Schema.Struct({ "q": Schema.String, "limit": Schema.optionalKey(Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))), "card": Schema.optionalKey(Schema.String), "group": Schema.optionalKey(Schema.String), "chat": Schema.optionalKey(Schema.String) })

export type SearchChats200 = globalThis.ReadonlyArray<Chats_Found>

export const SearchChats200 = Schema.Array(Chats_Found)

export type SearchChats400 = Failure

export const SearchChats400 = Failure

export type ReadConnection200 = Connection_Shown

export const ReadConnection200 = Connection_Shown

export type ReadConnection400 = Failure

export const ReadConnection400 = Failure

export type ChooseConnectionRequestJson = Connection_Chosen

export const ChooseConnectionRequestJson = Connection_Chosen

export type ChooseConnection200 = Connection_Shown

export const ChooseConnection200 = Connection_Shown

export type ChooseConnection400 = Failure

export const ChooseConnection400 = Failure

export type ReadTextConnection200 = Text_Shown

export const ReadTextConnection200 = Text_Shown

export type ChooseTextConnectionRequestJson = Text_Chosen

export const ChooseTextConnectionRequestJson = Text_Chosen

export type ChooseTextConnection200 = Text_Shown

export const ChooseTextConnection200 = Text_Shown

export type ChooseTextConnection400 = Failure

export const ChooseTextConnection400 = Failure

export type ChooseTextConnection404 = Failure

export const ChooseTextConnection404 = Failure

export type ReadTextTemplatePathParams = { readonly "kind": string, readonly "name": string }

export const ReadTextTemplatePathParams = Schema.Struct({ "kind": Schema.String, "name": Schema.String })

export type ReadTextTemplate200 = { readonly [x: string]: Schema.Json }

export const ReadTextTemplate200 = Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })).check(Schema.isPropertyNames(Schema.String).annotate({ "expected": "an object with property names matching the schema" }))

export type ReadTextTemplate400 = Failure

export const ReadTextTemplate400 = Failure

export type ReadTextTemplate404 = Failure

export const ReadTextTemplate404 = Failure

export type ListGlobalDataBank200 = globalThis.ReadonlyArray<Data_bank_Listed>

export const ListGlobalDataBank200 = Schema.Array(Data_bank_Listed)

export type AddGlobalDataBankRequestJson = Data_bank_File

export const AddGlobalDataBankRequestJson = Data_bank_File

export type AddGlobalDataBank200 = globalThis.ReadonlyArray<Data_bank_Listed>

export const AddGlobalDataBank200 = Schema.Array(Data_bank_Listed)

export type AddGlobalDataBank400 = Failure

export const AddGlobalDataBank400 = Failure

export type RemoveGlobalDataBankParams = { readonly "url": string }

export const RemoveGlobalDataBankParams = Schema.Struct({ "url": Schema.String })

export type RemoveGlobalDataBank404 = Failure

export const RemoveGlobalDataBank404 = Failure

export type SwitchDataBankRequestJson = Data_bank_Switched

export const SwitchDataBankRequestJson = Data_bank_Switched

export type DiscoverDeckRequestJson = Discover_DeckRequest

export const DiscoverDeckRequestJson = Discover_DeckRequest

export type DiscoverDeck200 = Discover_DeckResponse

export const DiscoverDeck200 = Discover_DeckResponse

export type DiscoverDeck400 = Failure

export const DiscoverDeck400 = Failure

export type StartDiscoverEmbedRequestJson = Discover_StartEmbed

export const StartDiscoverEmbedRequestJson = Discover_StartEmbed

export type StartDiscoverEmbed200 = Discover_JobStatus

export const StartDiscoverEmbed200 = Discover_JobStatus

export type StartDiscoverEmbed400 = Failure

export const StartDiscoverEmbed400 = Failure

export type StartDiscoverEmbed409 = Failure

export const StartDiscoverEmbed409 = Failure

export type RecordDiscoverEventRequestJson = Discover_RecordEvent

export const RecordDiscoverEventRequestJson = Discover_RecordEvent

export type RecordDiscoverEvent200 = Discover_RecordedEvent

export const RecordDiscoverEvent200 = Discover_RecordedEvent

export type RecordDiscoverEvent400 = Failure

export const RecordDiscoverEvent400 = Failure

export type UndoDiscoverEventPathParams = { readonly "id": number }

export const UndoDiscoverEventPathParams = Schema.Struct({ "id": Schema.Number.annotate({ "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })) })

export type UndoDiscoverEvent200 = Discover_UndoneEvent

export const UndoDiscoverEvent200 = Discover_UndoneEvent

export type CancelDiscoverJob200 = Discover_JobStatus

export const CancelDiscoverJob200 = Discover_JobStatus

export type ResetDiscoverEvents200 = Discover_ResetResult

export const ResetDiscoverEvents200 = Discover_ResetResult

export type StartDiscoverRetagRequestJson = Discover_StartRetag

export const StartDiscoverRetagRequestJson = Discover_StartRetag

export type StartDiscoverRetag200 = Discover_JobStatus

export const StartDiscoverRetag200 = Discover_JobStatus

export type StartDiscoverRetag400 = Failure

export const StartDiscoverRetag400 = Failure

export type StartDiscoverRetag409 = Failure

export const StartDiscoverRetag409 = Failure

export type DiscoverStatus200 = Discover_Status

export const DiscoverStatus200 = Discover_Status

export type EventsParams = { readonly "Last-Event-ID"?: string | null }

export const EventsParams = Schema.Struct({ "Last-Event-ID": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null])) })

export type Events200Sse = Change

export const Events200Sse = Change

export type ShowExpressionSettings200 = Expressions_Settings

export const ShowExpressionSettings200 = Expressions_Settings

export type ChangeExpressionSettingsRequestJson = Expressions_Settings

export const ChangeExpressionSettingsRequestJson = Expressions_Settings

export type ChangeExpressionSettings200 = Expressions_Settings

export const ChangeExpressionSettings200 = Expressions_Settings

export type ChangeExpressionSettings400 = Failure

export const ChangeExpressionSettings400 = Failure

export type ListGroups200 = globalThis.ReadonlyArray<Groups_Group>

export const ListGroups200 = Schema.Array(Groups_Group)

export type CreateGroupRequestJson = Groups_Created

export const CreateGroupRequestJson = Groups_Created

export type CreateGroup201 = Groups_Group

export const CreateGroup201 = Groups_Group

export type CreateGroup400 = Failure

export const CreateGroup400 = Failure

export type GetGroupPathParams = { readonly "group": string }

export const GetGroupPathParams = Schema.Struct({ "group": Schema.String })

export type GetGroup200 = Groups_Group

export const GetGroup200 = Groups_Group

export type GetGroup404 = Failure

export const GetGroup404 = Failure

export type SaveGroupPathParams = { readonly "group": string }

export const SaveGroupPathParams = Schema.Struct({ "group": Schema.String })

export type SaveGroupRequestJson = Groups_Edited

export const SaveGroupRequestJson = Groups_Edited

export type SaveGroup200 = Groups_Group

export const SaveGroup200 = Groups_Group

export type SaveGroup400 = Failure

export const SaveGroup400 = Failure

export type SaveGroup404 = Failure

export const SaveGroup404 = Failure

export type DeleteGroupPathParams = { readonly "group": string }

export const DeleteGroupPathParams = Schema.Struct({ "group": Schema.String })

export type DeleteGroup404 = Failure

export const DeleteGroup404 = Failure

export type ListGroupChatsPathParams = { readonly "group": string }

export const ListGroupChatsPathParams = Schema.Struct({ "group": Schema.String })

export type ListGroupChats200 = globalThis.ReadonlyArray<Groups_Chat>

export const ListGroupChats200 = Schema.Array(Groups_Chat)

export type ListGroupChats404 = Failure

export const ListGroupChats404 = Failure

export type StartGroupChatPathParams = { readonly "group": string }

export const StartGroupChatPathParams = Schema.Struct({ "group": Schema.String })

export type StartGroupChat201 = Chats_Named

export const StartGroupChat201 = Chats_Named

export type StartGroupChat404 = Failure

export const StartGroupChat404 = Failure

export type ReadGroupChatParams = { readonly "before"?: number, readonly "limit"?: number }

export const ReadGroupChatParams = Schema.Struct({ "before": Schema.optionalKey(Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))), "limit": Schema.optionalKey(Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))) })

export type ReadGroupChatPathParams = { readonly "group": string, readonly "chat": string }

export const ReadGroupChatPathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String })

export type ReadGroupChat200 = Chats_Page

export const ReadGroupChat200 = Chats_Page

export type ReadGroupChat404 = Failure

export const ReadGroupChat404 = Failure

export type DeleteGroupChatPathParams = { readonly "group": string, readonly "chat": string }

export const DeleteGroupChatPathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String })

export type DeleteGroupChat404 = Failure

export const DeleteGroupChat404 = Failure

export type OpenGroupChatPathParams = { readonly "group": string, readonly "chat": string }

export const OpenGroupChatPathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String })

export type OpenGroupChat404 = Failure

export const OpenGroupChat404 = Failure

export type AppendGroupMessagePathParams = { readonly "group": string, readonly "chat": string }

export const AppendGroupMessagePathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String })

export type AppendGroupMessageRequestJson = Chats_Posted

export const AppendGroupMessageRequestJson = Chats_Posted

export type AppendGroupMessage201 = Chats_Added

export const AppendGroupMessage201 = Chats_Added

export type AppendGroupMessage400 = Failure

export const AppendGroupMessage400 = Failure

export type AppendGroupMessage404 = Failure

export const AppendGroupMessage404 = Failure

export type AppendGroupMessage409 = Failure

export const AppendGroupMessage409 = Failure

export type EditGroupMessagePathParams = { readonly "group": string, readonly "chat": string, readonly "index": number }

export const EditGroupMessagePathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String, "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) })

export type EditGroupMessageRequestJson = Chats_Edited

export const EditGroupMessageRequestJson = Chats_Edited

export type EditGroupMessage200 = Chats_Changed

export const EditGroupMessage200 = Chats_Changed

export type EditGroupMessage404 = Failure

export const EditGroupMessage404 = Failure

export type EditGroupMessage409 = Failure

export const EditGroupMessage409 = Failure

export type DeleteGroupMessageParams = { readonly "revision": string, readonly "from"?: boolean }

export const DeleteGroupMessageParams = Schema.Struct({ "revision": Schema.String, "from": Schema.optionalKey(Schema.Boolean) })

export type DeleteGroupMessagePathParams = { readonly "group": string, readonly "chat": string, readonly "index": number }

export const DeleteGroupMessagePathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String, "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) })

export type DeleteGroupMessage200 = Chats_Changed

export const DeleteGroupMessage200 = Chats_Changed

export type DeleteGroupMessage404 = Failure

export const DeleteGroupMessage404 = Failure

export type DeleteGroupMessage409 = Failure

export const DeleteGroupMessage409 = Failure

export type HideGroupMessagePathParams = { readonly "group": string, readonly "chat": string, readonly "index": number }

export const HideGroupMessagePathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String, "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) })

export type HideGroupMessageRequestJson = Chats_Hidden

export const HideGroupMessageRequestJson = Chats_Hidden

export type HideGroupMessage200 = Chats_Changed

export const HideGroupMessage200 = Chats_Changed

export type HideGroupMessage404 = Failure

export const HideGroupMessage404 = Failure

export type HideGroupMessage409 = Failure

export const HideGroupMessage409 = Failure

export type PickGroupSwipePathParams = { readonly "group": string, readonly "chat": string, readonly "index": number }

export const PickGroupSwipePathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String, "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) })

export type PickGroupSwipeRequestJson = Chats_Picked

export const PickGroupSwipeRequestJson = Chats_Picked

export type PickGroupSwipe200 = Chats_Changed

export const PickGroupSwipe200 = Chats_Changed

export type PickGroupSwipe400 = Failure

export const PickGroupSwipe400 = Failure

export type PickGroupSwipe404 = Failure

export const PickGroupSwipe404 = Failure

export type PickGroupSwipe409 = Failure

export const PickGroupSwipe409 = Failure

export type AddGroupSwipePathParams = { readonly "group": string, readonly "chat": string, readonly "index": number }

export const AddGroupSwipePathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String, "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) })

export type AddGroupSwipeRequestJson = Chats_Swiped

export const AddGroupSwipeRequestJson = Chats_Swiped

export type AddGroupSwipe201 = Chats_Added

export const AddGroupSwipe201 = Chats_Added

export type AddGroupSwipe400 = Failure

export const AddGroupSwipe400 = Failure

export type AddGroupSwipe404 = Failure

export const AddGroupSwipe404 = Failure

export type AddGroupSwipe409 = Failure

export const AddGroupSwipe409 = Failure

export type RenameGroupChatPathParams = { readonly "group": string, readonly "chat": string }

export const RenameGroupChatPathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String })

export type RenameGroupChatRequestJson = Groups_NewName

export const RenameGroupChatRequestJson = Groups_NewName

export type RenameGroupChat200 = Chats_Named

export const RenameGroupChat200 = Chats_Named

export type RenameGroupChat400 = Failure

export const RenameGroupChat400 = Failure

export type RenameGroupChat404 = Failure

export const RenameGroupChat404 = Failure

export type SetGroupChatNotePathParams = { readonly "group": string, readonly "chat": string }

export const SetGroupChatNotePathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String })

export type SetGroupChatNoteRequestJson = Chats_Noted

export const SetGroupChatNoteRequestJson = Chats_Noted

export type SetGroupChatNote200 = Chats_Changed

export const SetGroupChatNote200 = Chats_Changed

export type SetGroupChatNote404 = Failure

export const SetGroupChatNote404 = Failure

export type SetGroupChatNote409 = Failure

export const SetGroupChatNote409 = Failure

export type GroupReplyPathParams = { readonly "group": string, readonly "chat": string }

export const GroupReplyPathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String })

export type GroupReplyRequestJson = Reply_GroupAsked

export const GroupReplyRequestJson = Reply_GroupAsked

export type GroupReply200Sse = Reply_GroupStreamed

export const GroupReply200Sse = Reply_GroupStreamed

export type GroupReply400 = Failure

export const GroupReply400 = Failure

export type GroupReply404 = Failure

export const GroupReply404 = Failure

export type GroupReply409 = Failure

export const GroupReply409 = Failure

export type StopGroupReplyPathParams = { readonly "group": string, readonly "chat": string }

export const StopGroupReplyPathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String })

export type StopGroupReply404 = Failure

export const StopGroupReply404 = Failure

export type GroupReplyPromptPathParams = { readonly "group": string, readonly "chat": string }

export const GroupReplyPromptPathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String })

export type GroupReplyPromptRequestJson = Reply_GroupAsked

export const GroupReplyPromptRequestJson = Reply_GroupAsked

export type GroupReplyPrompt200 = Reply_GroupPrompt

export const GroupReplyPrompt200 = Reply_GroupPrompt

export type GroupReplyPrompt400 = Failure

export const GroupReplyPrompt400 = Failure

export type GroupReplyPrompt404 = Failure

export const GroupReplyPrompt404 = Failure

export type GroupReplyPrompt409 = Failure

export const GroupReplyPrompt409 = Failure

export type ShowGroupSummaryPathParams = { readonly "group": string, readonly "chat": string }

export const ShowGroupSummaryPathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String })

export type ShowGroupSummary200 = Summary_Shown

export const ShowGroupSummary200 = Summary_Shown

export type ShowGroupSummary404 = Failure

export const ShowGroupSummary404 = Failure

export type WriteGroupSummaryPathParams = { readonly "group": string, readonly "chat": string }

export const WriteGroupSummaryPathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String })

export type WriteGroupSummaryRequestJson = Summary_Written

export const WriteGroupSummaryRequestJson = Summary_Written

export type WriteGroupSummary200 = Summary_Shown

export const WriteGroupSummary200 = Summary_Shown

export type WriteGroupSummary404 = Failure

export const WriteGroupSummary404 = Failure

export type WriteGroupSummary409 = Failure

export const WriteGroupSummary409 = Failure

export type SummarizeGroupParams = { readonly "model"?: string }

export const SummarizeGroupParams = Schema.Struct({ "model": Schema.optionalKey(Schema.String) })

export type SummarizeGroupPathParams = { readonly "group": string, readonly "chat": string }

export const SummarizeGroupPathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String })

export type SummarizeGroup200 = Summary_Shown

export const SummarizeGroup200 = Summary_Shown

export type SummarizeGroup400 = Failure

export const SummarizeGroup400 = Failure

export type SummarizeGroup404 = Failure

export const SummarizeGroup404 = Failure

export type SummarizeGroup409 = Failure

export const SummarizeGroup409 = Failure

export type RestoreGroupSummaryParams = { readonly "revision": string }

export const RestoreGroupSummaryParams = Schema.Struct({ "revision": Schema.String })

export type RestoreGroupSummaryPathParams = { readonly "group": string, readonly "chat": string }

export const RestoreGroupSummaryPathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String })

export type RestoreGroupSummary200 = Summary_Shown

export const RestoreGroupSummary200 = Summary_Shown

export type RestoreGroupSummary404 = Failure

export const RestoreGroupSummary404 = Failure

export type RestoreGroupSummary409 = Failure

export const RestoreGroupSummary409 = Failure

export type LinkGroupChatWorldPathParams = { readonly "group": string, readonly "chat": string }

export const LinkGroupChatWorldPathParams = Schema.Struct({ "group": Schema.String, "chat": Schema.String })

export type LinkGroupChatWorldRequestJson = Chats_Linked

export const LinkGroupChatWorldRequestJson = Chats_Linked

export type LinkGroupChatWorld404 = Failure

export const LinkGroupChatWorld404 = Failure

export type Health200 = Health

export const Health200 = Health

export type ListImageModels200 = Sd_DrawingModels

export const ListImageModels200 = Sd_DrawingModels

export type ListImageModels400 = Failure

export const ListImageModels400 = Failure

export type ListImageModels502 = Failure

export const ListImageModels502 = Failure

export type ShowImageSettings200 = Sd_Settings

export const ShowImageSettings200 = Sd_Settings

export type ChangeImageSettingsRequestJson = Sd_Settings

export const ChangeImageSettingsRequestJson = Sd_Settings

export type ChangeImageSettings200 = Sd_Settings

export const ChangeImageSettings200 = Sd_Settings

export type ChangeImageSettings400 = Failure

export const ChangeImageSettings400 = Failure

export type ListKeys200 = globalThis.ReadonlyArray<Keys_Provider>

export const ListKeys200 = Schema.Array(Keys_Provider)

export type FinishOpenRouterOAuthRequestJson = Oauth_Exchange

export const FinishOpenRouterOAuthRequestJson = Oauth_Exchange

export type FinishOpenRouterOAuth200 = Keys_Shown

export const FinishOpenRouterOAuth200 = Keys_Shown

export type FinishOpenRouterOAuth400 = Failure

export const FinishOpenRouterOAuth400 = Failure

export type FinishOpenRouterOAuth502 = Failure

export const FinishOpenRouterOAuth502 = Failure

export type StartOpenRouterOAuthRequestJson = Oauth_Start

export const StartOpenRouterOAuthRequestJson = Oauth_Start

export type StartOpenRouterOAuth200 = Oauth_Started

export const StartOpenRouterOAuth200 = Oauth_Started

export type StartOpenRouterOAuth400 = Failure

export const StartOpenRouterOAuth400 = Failure

export type ShowKeysPathParams = { readonly "provider": string }

export const ShowKeysPathParams = Schema.Struct({ "provider": Schema.String })

export type ShowKeys200 = Keys_Shown

export const ShowKeys200 = Keys_Shown

export type ShowKeys404 = Failure

export const ShowKeys404 = Failure

export type AddKeyPathParams = { readonly "provider": string }

export const AddKeyPathParams = Schema.Struct({ "provider": Schema.String })

export type AddKeyRequestJson = Keys_Given

export const AddKeyRequestJson = Keys_Given

export type AddKey200 = Keys_Shown

export const AddKey200 = Keys_Shown

export type AddKey400 = Failure

export const AddKey400 = Failure

export type AddKey404 = Failure

export const AddKey404 = Failure

export type ClearKeyPathParams = { readonly "provider": string }

export const ClearKeyPathParams = Schema.Struct({ "provider": Schema.String })

export type ClearKey200 = Keys_Shown

export const ClearKey200 = Keys_Shown

export type ClearKey404 = Failure

export const ClearKey404 = Failure

export type RemoveKeyPathParams = { readonly "provider": string, readonly "id": string }

export const RemoveKeyPathParams = Schema.Struct({ "provider": Schema.String, "id": Schema.String })

export type RemoveKey200 = Keys_Shown

export const RemoveKey200 = Keys_Shown

export type RemoveKey404 = Failure

export const RemoveKey404 = Failure

export type PickKeyPathParams = { readonly "provider": string, readonly "id": string }

export const PickKeyPathParams = Schema.Struct({ "provider": Schema.String, "id": Schema.String })

export type PickKey200 = Keys_Shown

export const PickKey200 = Keys_Shown

export type PickKey404 = Failure

export const PickKey404 = Failure

export type ShowExternalMedia200 = Media_External

export const ShowExternalMedia200 = Media_External

export type SwitchExternalMediaRequestJson = Media_Switch

export const SwitchExternalMediaRequestJson = Media_Switch

export type SwitchExternalMedia200 = Media_External

export const SwitchExternalMedia200 = Media_External

export type SettleExternalMediaPathParams = { readonly "card": string }

export const SettleExternalMediaPathParams = Schema.Struct({ "card": Schema.String })

export type SettleExternalMediaRequestJson = Media_Settling

export const SettleExternalMediaRequestJson = Media_Settling

export type SettleExternalMedia200 = Media_External

export const SettleExternalMedia200 = Media_External

export type SettleExternalMedia400 = Failure

export const SettleExternalMedia400 = Failure

export type ShowMessageLook200 = Media_Look

export const ShowMessageLook200 = Media_Look

export type ChangeMessageLookRequestJson = Media_LookChange

export const ChangeMessageLookRequestJson = Media_LookChange

export type ChangeMessageLook200 = Media_Look

export const ChangeMessageLook200 = Media_Look

export type ChangeMessageLook400 = Failure

export const ChangeMessageLook400 = Failure

export type ListModels200 = Models_Listed

export const ListModels200 = Models_Listed

export type ListModels400 = Failure

export const ListModels400 = Failure

export type ListModels502 = Failure

export const ListModels502 = Failure

export type ListPersonas200 = Personas_Listed

export const ListPersonas200 = Personas_Listed

export type PickDefaultPersonaRequestJson = Personas_Picked

export const PickDefaultPersonaRequestJson = Personas_Picked

export type PickDefaultPersona404 = Failure

export const PickDefaultPersona404 = Failure

export type ListPersonaPictures200 = globalThis.ReadonlyArray<string>

export const ListPersonaPictures200 = Schema.Array(Schema.String)

export type WritePersonaPathParams = { readonly "avatar": string }

export const WritePersonaPathParams = Schema.Struct({ "avatar": Schema.String })

export type WritePersonaRequestJson = Personas_Fields

export const WritePersonaRequestJson = Personas_Fields

export type WritePersona200 = Personas_Shown

export const WritePersona200 = Personas_Shown

export type WritePersona400 = Failure

export const WritePersona400 = Failure

export type DeletePersonaPathParams = { readonly "avatar": string }

export const DeletePersonaPathParams = Schema.Struct({ "avatar": Schema.String })

export type DeletePersona404 = Failure

export const DeletePersona404 = Failure

export type ReadPersonaPictureParams = { readonly "v"?: string }

export const ReadPersonaPictureParams = Schema.Struct({ "v": Schema.optionalKey(Schema.String) })

export type ReadPersonaPicturePathParams = { readonly "avatar": string }

export const ReadPersonaPicturePathParams = Schema.Struct({ "avatar": Schema.String })

export type ReadPersonaPicture404 = Failure

export const ReadPersonaPicture404 = Failure

export type ReplacePersonaPictureParams = { readonly "x"?: number, readonly "y"?: number, readonly "width"?: number, readonly "height"?: number, readonly "resize"?: boolean }

export const ReplacePersonaPictureParams = Schema.Struct({ "x": Schema.optionalKey(Schema.Number.annotate({ "format": "int32" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))), "y": Schema.optionalKey(Schema.Number.annotate({ "format": "int32" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))), "width": Schema.optionalKey(Schema.Number.annotate({ "format": "int32" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))), "height": Schema.optionalKey(Schema.Number.annotate({ "format": "int32" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))), "resize": Schema.optionalKey(Schema.Boolean) })

export type ReplacePersonaPicturePathParams = { readonly "avatar": string }

export const ReplacePersonaPicturePathParams = Schema.Struct({ "avatar": Schema.String })

export type ReplacePersonaPicture400 = Failure

export const ReplacePersonaPicture400 = Failure

export type DeletePersonaPicturePathParams = { readonly "avatar": string }

export const DeletePersonaPicturePathParams = Schema.Struct({ "avatar": Schema.String })

export type DeletePersonaPicture404 = Failure

export const DeletePersonaPicture404 = Failure

export type ReadPersonaThumbnailParams = { readonly "v"?: string }

export const ReadPersonaThumbnailParams = Schema.Struct({ "v": Schema.optionalKey(Schema.String) })

export type ReadPersonaThumbnailPathParams = { readonly "avatar": string }

export const ReadPersonaThumbnailPathParams = Schema.Struct({ "avatar": Schema.String })

export type ReadPersonaThumbnail404 = Failure

export const ReadPersonaThumbnail404 = Failure

export type ListPresets200 = Presets_Listed

export const ListPresets200 = Presets_Listed

export type PickActivePresetRequestJson = Presets_Picked

export const PickActivePresetRequestJson = Presets_Picked

export type PickActivePreset404 = Failure

export const PickActivePreset404 = Failure

export type ReadPresetPathParams = { readonly "name": string }

export const ReadPresetPathParams = Schema.Struct({ "name": Schema.String })

export type ReadPreset200 = { readonly [x: string]: Schema.Json }

export const ReadPreset200 = Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })).check(Schema.isPropertyNames(Schema.String).annotate({ "expected": "an object with property names matching the schema" }))

export type ReadPreset404 = Failure

export const ReadPreset404 = Failure

export type SavePresetPathParams = { readonly "name": string }

export const SavePresetPathParams = Schema.Struct({ "name": Schema.String })

export type SavePresetRequestJson = { readonly [x: string]: Schema.Json }

export const SavePresetRequestJson = Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })).check(Schema.isPropertyNames(Schema.String).annotate({ "expected": "an object with property names matching the schema" }))

export type SavePreset400 = Failure

export const SavePreset400 = Failure

export type DeletePresetPathParams = { readonly "name": string }

export const DeletePresetPathParams = Schema.Struct({ "name": Schema.String })

export type DeletePreset404 = Failure

export const DeletePreset404 = Failure

export type SetPromptOrderPathParams = { readonly "name": string }

export const SetPromptOrderPathParams = Schema.Struct({ "name": Schema.String })

export type SetPromptOrderRequestJson = Presets_Ordered

export const SetPromptOrderRequestJson = Presets_Ordered

export type SetPromptOrder404 = Failure

export const SetPromptOrder404 = Failure

export type CreatePresetPromptPathParams = { readonly "name": string }

export const CreatePresetPromptPathParams = Schema.Struct({ "name": Schema.String })

export type CreatePresetPromptRequestJson = Presets_Changed

export const CreatePresetPromptRequestJson = Presets_Changed

export type CreatePresetPrompt201 = Presets_Created

export const CreatePresetPrompt201 = Presets_Created

export type CreatePresetPrompt400 = Failure

export const CreatePresetPrompt400 = Failure

export type CreatePresetPrompt404 = Failure

export const CreatePresetPrompt404 = Failure

export type ChangePresetPromptPathParams = { readonly "name": string, readonly "identifier": string }

export const ChangePresetPromptPathParams = Schema.Struct({ "name": Schema.String, "identifier": Schema.String })

export type ChangePresetPromptRequestJson = Presets_Changed

export const ChangePresetPromptRequestJson = Presets_Changed

export type ChangePresetPrompt404 = Failure

export const ChangePresetPrompt404 = Failure

export type DeletePresetPromptPathParams = { readonly "name": string, readonly "identifier": string }

export const DeletePresetPromptPathParams = Schema.Struct({ "name": Schema.String, "identifier": Schema.String })

export type DeletePresetPrompt400 = Failure

export const DeletePresetPrompt400 = Failure

export type DeletePresetPrompt404 = Failure

export const DeletePresetPrompt404 = Failure

export type ListProfiles200 = Profiles_Listed

export const ListProfiles200 = Profiles_Listed

export type AddProfileRequestJson = Profiles_Profile

export const AddProfileRequestJson = Profiles_Profile

export type AddProfile200 = Profiles_Profile

export const AddProfile200 = Profiles_Profile

export type AddProfile400 = Failure

export const AddProfile400 = Failure

export type CaptureProfileRequestJson = Profiles_Captured

export const CaptureProfileRequestJson = Profiles_Captured

export type CaptureProfile200 = Profiles_Profile

export const CaptureProfile200 = Profiles_Profile

export type CaptureProfile400 = Failure

export const CaptureProfile400 = Failure

export type ReplaceProfilePathParams = { readonly "id": string }

export const ReplaceProfilePathParams = Schema.Struct({ "id": Schema.String })

export type ReplaceProfileRequestJson = Profiles_Profile

export const ReplaceProfileRequestJson = Profiles_Profile

export type ReplaceProfile200 = Profiles_Profile

export const ReplaceProfile200 = Profiles_Profile

export type ReplaceProfile400 = Failure

export const ReplaceProfile400 = Failure

export type ReplaceProfile404 = Failure

export const ReplaceProfile404 = Failure

export type DeleteProfilePathParams = { readonly "id": string }

export const DeleteProfilePathParams = Schema.Struct({ "id": Schema.String })

export type DeleteProfile404 = Failure

export const DeleteProfile404 = Failure

export type ApplyProfilePathParams = { readonly "id": string }

export const ApplyProfilePathParams = Schema.Struct({ "id": Schema.String })

export type ApplyProfile200 = Profiles_Applied

export const ApplyProfile200 = Profiles_Applied

export type ApplyProfile404 = Failure

export const ApplyProfile404 = Failure

export type ListQuickReplySets200 = Quick_replies_Listed

export const ListQuickReplySets200 = Quick_replies_Listed

export type ReadQuickReplySetPathParams = { readonly "name": string }

export const ReadQuickReplySetPathParams = Schema.Struct({ "name": Schema.String })

export type ReadQuickReplySet200 = { readonly [x: string]: Schema.Json }

export const ReadQuickReplySet200 = Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })).check(Schema.isPropertyNames(Schema.String).annotate({ "expected": "an object with property names matching the schema" }))

export type ReadQuickReplySet404 = Failure

export const ReadQuickReplySet404 = Failure

export type SaveQuickReplySetPathParams = { readonly "name": string }

export const SaveQuickReplySetPathParams = Schema.Struct({ "name": Schema.String })

export type SaveQuickReplySetRequestJson = { readonly [x: string]: Schema.Json }

export const SaveQuickReplySetRequestJson = Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })).check(Schema.isPropertyNames(Schema.String).annotate({ "expected": "an object with property names matching the schema" }))

export type SaveQuickReplySet400 = Failure

export const SaveQuickReplySet400 = Failure

export type DeleteQuickReplySetPathParams = { readonly "name": string }

export const DeleteQuickReplySetPathParams = Schema.Struct({ "name": Schema.String })

export type DeleteQuickReplySet404 = Failure

export const DeleteQuickReplySet404 = Failure

export type RenameQuickReplySetPathParams = { readonly "name": string }

export const RenameQuickReplySetPathParams = Schema.Struct({ "name": Schema.String })

export type RenameQuickReplySetRequestJson = Quick_replies_Renamed

export const RenameQuickReplySetRequestJson = Quick_replies_Renamed

export type RenameQuickReplySet400 = Failure

export const RenameQuickReplySet400 = Failure

export type RenameQuickReplySet404 = Failure

export const RenameQuickReplySet404 = Failure

export type ReadQuickReplySettings200 = Quick_replies_Setup

export const ReadQuickReplySettings200 = Quick_replies_Setup

export type PickQuickReplySetsRequestJson = Quick_replies_Picked

export const PickQuickReplySetsRequestJson = Quick_replies_Picked

export type SetQuickReplySwitchesRequestJson = Quick_replies_Switched

export const SetQuickReplySwitchesRequestJson = Quick_replies_Switched

export type SetRegexAllowedRequestJson = Display_AllowRequest

export const SetRegexAllowedRequestJson = Display_AllowRequest

export type SetRegexAllowed200 = Display_Overview

export const SetRegexAllowed200 = Display_Overview

export type SetRegexAllowed400 = Failure

export const SetRegexAllowed400 = Failure

export type ListDisplayScriptsParams = { readonly "card"?: string }

export const ListDisplayScriptsParams = Schema.Struct({ "card": Schema.optionalKey(Schema.String) })

export type ListDisplayScripts200 = Display_Scripts

export const ListDisplayScripts200 = Display_Scripts

export type ReadRegexOverview200 = Display_Overview

export const ReadRegexOverview200 = Display_Overview

export type CreateRegexScriptRequestJson = Display_EditScript

export const CreateRegexScriptRequestJson = Display_EditScript

export type CreateRegexScript200 = Display_Overview

export const CreateRegexScript200 = Display_Overview

export type CreateRegexScript400 = Failure

export const CreateRegexScript400 = Failure

export type ToggleRegexScriptPathParams = { readonly "id": string }

export const ToggleRegexScriptPathParams = Schema.Struct({ "id": Schema.String })

export type ToggleRegexScriptRequestJson = Display_ToggleScript

export const ToggleRegexScriptRequestJson = Display_ToggleScript

export type ToggleRegexScript200 = Display_Overview

export const ToggleRegexScript200 = Display_Overview

export type ToggleRegexScript404 = Failure

export const ToggleRegexScript404 = Failure

export type DeleteRegexScriptPathParams = { readonly "id": string }

export const DeleteRegexScriptPathParams = Schema.Struct({ "id": Schema.String })

export type DeleteRegexScript200 = Display_Overview

export const DeleteRegexScript200 = Display_Overview

export type DeleteRegexScript404 = Failure

export const DeleteRegexScript404 = Failure

export type UpdateRegexScriptPathParams = { readonly "id": string }

export const UpdateRegexScriptPathParams = Schema.Struct({ "id": Schema.String })

export type UpdateRegexScriptRequestJson = Display_EditScript

export const UpdateRegexScriptRequestJson = Display_EditScript

export type UpdateRegexScript200 = Display_Overview

export const UpdateRegexScript200 = Display_Overview

export type UpdateRegexScript400 = Failure

export const UpdateRegexScript400 = Failure

export type UpdateRegexScript404 = Failure

export const UpdateRegexScript404 = Failure

export type ListScriptCommands200 = globalThis.ReadonlyArray<Script_Listed>

export const ListScriptCommands200 = Schema.Array(Script_Listed)

export type SynthesizeSpeechRequestJson = Speech_Spoken

export const SynthesizeSpeechRequestJson = Speech_Spoken

export type SynthesizeSpeech400 = Failure

export const SynthesizeSpeech400 = Failure

export type SynthesizeSpeech502 = Failure

export const SynthesizeSpeech502 = Failure

export type ShowSpeechSettings200 = Speech_Settings

export const ShowSpeechSettings200 = Speech_Settings

export type ChangeSpeechSettingsRequestJson = Speech_Settings

export const ChangeSpeechSettingsRequestJson = Speech_Settings

export type ChangeSpeechSettings200 = Speech_Settings

export const ChangeSpeechSettings200 = Speech_Settings

export type ChangeSpeechSettings400 = Failure

export const ChangeSpeechSettings400 = Failure

export type ReadStats200 = Stats_Shown

export const ReadStats200 = Stats_Shown

export type RecalculateStats200 = Stats_Shown

export const RecalculateStats200 = Stats_Shown

export type ShowSummarySettings200 = Summary_Settings

export const ShowSummarySettings200 = Summary_Settings

export type ChangeSummarySettingsRequestJson = Summary_Settings

export const ChangeSummarySettingsRequestJson = Summary_Settings

export type ChangeSummarySettings200 = Summary_Settings

export const ChangeSummarySettings200 = Summary_Settings

export type ChangeSummarySettings400 = Failure

export const ChangeSummarySettings400 = Failure

export type ListTags200 = globalThis.ReadonlyArray<Tags_Shown>

export const ListTags200 = Schema.Array(Tags_Shown)

export type CreateTagRequestJson = Tags_New

export const CreateTagRequestJson = Tags_New

export type CreateTag200 = Tags_Shown

export const CreateTag200 = Tags_Shown

export type CreateTag201 = Tags_Shown

export const CreateTag201 = Tags_Shown

export type CreateTag400 = Failure

export const CreateTag400 = Failure

export type DeleteTagParams = { readonly "merge_into"?: string }

export const DeleteTagParams = Schema.Struct({ "merge_into": Schema.optionalKey(Schema.String) })

export type DeleteTagPathParams = { readonly "id": string }

export const DeleteTagPathParams = Schema.Struct({ "id": Schema.String })

export type DeleteTag400 = Failure

export const DeleteTag400 = Failure

export type DeleteTag404 = Failure

export const DeleteTag404 = Failure

export type ChangeTagPathParams = { readonly "id": string }

export const ChangeTagPathParams = Schema.Struct({ "id": Schema.String })

export type ChangeTagRequestJson = Tags_Changed

export const ChangeTagRequestJson = Tags_Changed

export type ChangeTag200 = Tags_Shown

export const ChangeTag200 = Tags_Shown

export type ChangeTag404 = Failure

export const ChangeTag404 = Failure

export type AssignTagPathParams = { readonly "id": string }

export const AssignTagPathParams = Schema.Struct({ "id": Schema.String })

export type AssignTagRequestJson = Tags_Members

export const AssignTagRequestJson = Tags_Members

export type AssignTag200 = Tags_Shown

export const AssignTag200 = Tags_Shown

export type AssignTag404 = Failure

export const AssignTag404 = Failure

export type UnassignTagPathParams = { readonly "id": string }

export const UnassignTagPathParams = Schema.Struct({ "id": Schema.String })

export type UnassignTagRequestJson = Tags_Members

export const UnassignTagRequestJson = Tags_Members

export type UnassignTag200 = Tags_Shown

export const UnassignTag200 = Tags_Shown

export type UnassignTag404 = Failure

export const UnassignTag404 = Failure

export type TranslateTextRequestJson = Translate_Wanted

export const TranslateTextRequestJson = Translate_Wanted

export type TranslateText200 = Translate_Text

export const TranslateText200 = Translate_Text

export type TranslateText400 = Failure

export const TranslateText400 = Failure

export type TranslateText502 = Failure

export const TranslateText502 = Failure

export type ShowTranslateKeys200 = Translate_Keys

export const ShowTranslateKeys200 = Translate_Keys

export type SetTranslateKeyPathParams = { readonly "secret": string }

export const SetTranslateKeyPathParams = Schema.Struct({ "secret": Schema.String })

export type SetTranslateKeyRequestJson = Translate_Given

export const SetTranslateKeyRequestJson = Translate_Given

export type SetTranslateKey200 = Translate_Keys

export const SetTranslateKey200 = Translate_Keys

export type SetTranslateKey400 = Failure

export const SetTranslateKey400 = Failure

export type SetTranslateKey404 = Failure

export const SetTranslateKey404 = Failure

export type ClearTranslateKeyPathParams = { readonly "secret": string }

export const ClearTranslateKeyPathParams = Schema.Struct({ "secret": Schema.String })

export type ClearTranslateKey200 = Translate_Keys

export const ClearTranslateKey200 = Translate_Keys

export type ClearTranslateKey404 = Failure

export const ClearTranslateKey404 = Failure

export type ShowTranslateSettings200 = Translate_Settings

export const ShowTranslateSettings200 = Translate_Settings

export type ChangeTranslateSettingsRequestJson = Translate_Settings

export const ChangeTranslateSettingsRequestJson = Translate_Settings

export type ChangeTranslateSettings200 = Translate_Settings

export const ChangeTranslateSettings200 = Translate_Settings

export type ChangeTranslateSettings400 = Failure

export const ChangeTranslateSettings400 = Failure

export type AddFile201 = Attachments_FileEntry

export const AddFile201 = Attachments_FileEntry

export type AddFile400 = Failure

export const AddFile400 = Failure

export type ReadFilePathParams = { readonly "name": string }

export const ReadFilePathParams = Schema.Struct({ "name": Schema.String })

export type ReadFile400 = Failure

export const ReadFile400 = Failure

export type ReadFile404 = Failure

export const ReadFile404 = Failure

export type DeleteFilePathParams = { readonly "name": string }

export const DeleteFilePathParams = Schema.Struct({ "name": Schema.String })

export type DeleteFile400 = Failure

export const DeleteFile400 = Failure

export type DeleteFile404 = Failure

export const DeleteFile404 = Failure

export type AddMediaPathParams = { readonly "folder": string }

export const AddMediaPathParams = Schema.Struct({ "folder": Schema.String })

export type AddMedia201 = Attachments_MediaEntry

export const AddMedia201 = Attachments_MediaEntry

export type AddMedia400 = Failure

export const AddMedia400 = Failure

export type ReadMediaPathParams = { readonly "folder": string, readonly "name": string }

export const ReadMediaPathParams = Schema.Struct({ "folder": Schema.String, "name": Schema.String })

export type ReadMedia400 = Failure

export const ReadMedia400 = Failure

export type ReadMedia404 = Failure

export const ReadMedia404 = Failure

export type DeleteMediaPathParams = { readonly "folder": string, readonly "name": string }

export const DeleteMediaPathParams = Schema.Struct({ "folder": Schema.String, "name": Schema.String })

export type DeleteMedia400 = Failure

export const DeleteMedia400 = Failure

export type DeleteMedia404 = Failure

export const DeleteMedia404 = Failure

export type ShowVectorSettings200 = Vectors_Settings

export const ShowVectorSettings200 = Vectors_Settings

export type ChangeVectorSettingsRequestJson = Vectors_Settings

export const ChangeVectorSettingsRequestJson = Vectors_Settings

export type ChangeVectorSettings200 = Vectors_Settings

export const ChangeVectorSettings200 = Vectors_Settings

export type ChangeVectorSettings400 = Failure

export const ChangeVectorSettings400 = Failure

export type ExportWorkspace400 = Failure

export const ExportWorkspace400 = Failure

export type ExportWorkspace500 = Failure

export const ExportWorkspace500 = Failure

export type ImportWorkspace200 = ImportReport

export const ImportWorkspace200 = ImportReport

export type ImportWorkspace400 = Failure

export const ImportWorkspace400 = Failure

export type ListWorlds200 = Worlds_Listed

export const ListWorlds200 = Worlds_Listed

export type PickGlobalWorldsRequestJson = Worlds_Global

export const PickGlobalWorldsRequestJson = Worlds_Global

export type ReadWorldSettings200 = Worlds_Settings

export const ReadWorldSettings200 = Worlds_Settings

export type SaveWorldSettingsRequestJson = Worlds_Settings

export const SaveWorldSettingsRequestJson = Worlds_Settings

export type ReadWorldPathParams = { readonly "name": string }

export const ReadWorldPathParams = Schema.Struct({ "name": Schema.String })

export type ReadWorld200 = { readonly [x: string]: Schema.Json }

export const ReadWorld200 = Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })).check(Schema.isPropertyNames(Schema.String).annotate({ "expected": "an object with property names matching the schema" }))

export type ReadWorld404 = Failure

export const ReadWorld404 = Failure

export type SaveWorldPathParams = { readonly "name": string }

export const SaveWorldPathParams = Schema.Struct({ "name": Schema.String })

export type SaveWorldRequestJson = { readonly [x: string]: Schema.Json }

export const SaveWorldRequestJson = Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })).check(Schema.isPropertyNames(Schema.String).annotate({ "expected": "an object with property names matching the schema" }))

export type SaveWorld400 = Failure

export const SaveWorld400 = Failure

export type DeleteWorldPathParams = { readonly "name": string }

export const DeleteWorldPathParams = Schema.Struct({ "name": Schema.String })

export type DeleteWorld404 = Failure

export const DeleteWorld404 = Failure

export type RenameWorldPathParams = { readonly "name": string }

export const RenameWorldPathParams = Schema.Struct({ "name": Schema.String })

export type RenameWorldRequestJson = Worlds_Renamed

export const RenameWorldRequestJson = Worlds_Renamed

export type RenameWorld200 = Worlds_Named

export const RenameWorld200 = Worlds_Named

export type RenameWorld400 = Failure

export const RenameWorld400 = Failure

export type RenameWorld404 = Failure

export const RenameWorld404 = Failure

export type RenameWorld409 = Failure

export const RenameWorld409 = Failure

export interface OperationConfig {
  /**
   * Whether or not the response should be included in the value returned from
   * an operation.
   *
   * If set to `true`, a tuple of `[A, HttpClientResponse]` will be returned,
   * where `A` is the success type of the operation.
   *
   * If set to `false`, only the success type of the operation will be returned.
   */
  readonly includeResponse?: boolean | undefined
}

/**
 * A utility type which optionally includes the response in the return result
 * of an operation based upon the value of the `includeResponse` configuration
 * option.
 */
export type WithOptionalResponse<A, Config extends OperationConfig | undefined> = Config extends {
  readonly includeResponse: true
} ? [A, HttpClientResponse.HttpClientResponse]
  : Config extends { readonly includeResponse?: false | undefined } | undefined ? A
  : A | [A, HttpClientResponse.HttpClientResponse]

export const make = <E, R>(
  httpClient: HttpClient.HttpClient.With<E, R>,
  options: {
    readonly transformClient?: ((client: HttpClient.HttpClient.With<E, R>) => Effect.Effect<HttpClient.HttpClient.With<E, R>>) | undefined
  } = {}
): TaverneApi<E, R> => {
  const unexpectedStatus = (response: HttpClientResponse.HttpClientResponse) =>
    Effect.flatMap(
      Effect.orElseSucceed(response.json, () => "Unexpected status code"),
      (description) =>
        Effect.fail(
          new HttpClientError.HttpClientError({
            reason: new HttpClientError.StatusCodeError({
              request: response.request,
              response,
              description: typeof description === "string" ? description : JSON.stringify(description),
            }),
          }),
        ),
    )
  const withResponse = <Config extends OperationConfig>(config: Config | undefined) => (
    f: (response: HttpClientResponse.HttpClientResponse) => Effect.Effect<any, any>,
  ): (request: HttpClientRequest.HttpClientRequest) => Effect.Effect<any, any, R> => {
    const withOptionalResponse = (
      config?.includeResponse
        ? (response: HttpClientResponse.HttpClientResponse) => Effect.map(f(response), (a) => [a, response])
        : (response: HttpClientResponse.HttpClientResponse) => f(response)
    ) as any
    return options?.transformClient
      ? (request) =>
          Effect.flatMap(
            Effect.flatMap(options.transformClient!(httpClient), (client) => client.execute(request)),
            withOptionalResponse
          )
      : (request) => Effect.flatMap(httpClient.execute(request), withOptionalResponse)
  }
  const __encodePathParam = (
    name: string,
    value: unknown,
    style: "simple" | "label" | "matrix",
    explode: boolean,
  ): string => {
    const encode = (value: unknown): string => {
      if (typeof value !== "string" && typeof value !== "number" && typeof value !== "boolean") {
        throw new TypeError("Path parameters must be scalars or arrays of scalars")
      }
      return encodeURIComponent(String(value)).replace(/[!'()*]/g, (char) => "%" + char.charCodeAt(0).toString(16).toUpperCase())
    }
    const values = Array.isArray(value) ? value.map(encode) : [encode(value)]
    if (values.length === 0) throw new TypeError("Path parameter arrays must be non-empty")
    switch (style) {
      case "simple": {
        const result = values.join(",")
        if (result === "") throw new TypeError("Path parameters must be non-empty")
        return result
      }
      case "label": return "." + values.join(explode ? "." : ",")
      case "matrix": {
        const prefix = ";" + encode(name)
        return explode
          ? values.map((value) => prefix + (value === "" ? "" : "=" + value)).join("")
          : prefix + "=" + values.join(",")
      }
    }
  }
  const __makePathRequest = (
    method: (url: string) => HttpClientRequest.HttpClientRequest,
    parameters: ReadonlyArray<unknown>,
    getPath: () => string,
  ) => Effect.suspend(() => {
    const fail = (description: string, cause?: unknown) => Effect.fail(
      new HttpClientError.HttpClientError({
        reason: new HttpClientError.InvalidUrlError({
          request: method(""),
          cause,
          description,
        }),
      }),
    )
    if (parameters.some((value) => typeof value === "string" && (value === "" || /^(?:\.|%2e){1,2}$/i.test(value)))) {
      return fail("Path parameters must be non-empty and cannot be dot segments")
    }
    let path: string
    try {
      path = getPath()
    } catch (cause) {
      return fail("Failed to encode path parameter", cause)
    }
    if (path.split("/").some((segment) => /^(?:\.|%2e){1,2}$/i.test(segment))) {
      return fail("Request paths cannot contain dot segments")
    }
    return Effect.succeed(method(path))
  })
  const executeStreamRequest = (request: HttpClientRequest.HttpClientRequest) =>
    Effect.suspend(() =>
      options.transformClient
        ? Effect.flatMap(options.transformClient(httpClient), (client) => HttpClient.filterStatusOk(client).execute(request))
        : HttpClient.filterStatusOk(httpClient).execute(request)
    )
  const sseRequest = <
     Type,
     DecodingServices
    >(
      schema: Schema.ConstraintDecoder<Type, DecodingServices>
    ) =>
    (
      request: HttpClientRequest.HttpClientRequest
    ): Stream.Stream<
      { readonly event: string; readonly id: string | undefined; readonly data: Type },
      E | HttpClientError.HttpClientError | SchemaError | Sse.Retry | Sse.SseError,
      R | DecodingServices
    > =>
      executeStreamRequest(request).pipe(
        Effect.map((response) => response.stream),
        Stream.unwrap,
        Stream.decodeText(),
        Stream.pipeThroughChannel(Sse.decodeDataSchema(schema))
      )
  const decodeBinary = (response: HttpClientResponse.HttpClientResponse) =>
    Effect.map(response.arrayBuffer, (buffer) => new Uint8Array(buffer))
  const binaryRequest = (request: HttpClientRequest.HttpClientRequest): Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R> =>
    executeStreamRequest(request).pipe(
      Effect.map((response) => response.stream),
      Stream.unwrap
    )
  const decodeSuccess =
    <Schema extends Schema.Constraint>(schema: Schema) =>
    (response: HttpClientResponse.HttpClientResponse) =>
      HttpClientResponse.schemaBodyJson(schema)(response)
  const decodeError =
    <const Tag extends string, Schema extends Schema.Constraint>(tag: Tag, schema: Schema) =>
    (response: HttpClientResponse.HttpClientResponse) =>
      Effect.flatMap(
        HttpClientResponse.schemaBodyJson(schema)(response),
        (cause) => Effect.fail(TaverneApiError(tag, cause, response)),
      )
  return {
    httpClient,
    "askAssistant": (options: Parameters<TaverneApi["askAssistant"]>[0]) => HttpClientRequest.post("/api/assistant").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "400": decodeError("AskAssistant400", AskAssistant400),
      orElse: unexpectedStatus
    }))
    ),
    "askAssistantSse": (options) => HttpClientRequest.post("/api/assistant").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      sseRequest(AskAssistant200Sse)
    ),
    "applyAssistantChange": (options: Parameters<TaverneApi["applyAssistantChange"]>[0]) => HttpClientRequest.post("/api/assistant/apply").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ApplyAssistantChange200),
      "400": decodeError("ApplyAssistantChange400", ApplyAssistantChange400),
      "404": decodeError("ApplyAssistantChange404", ApplyAssistantChange404),
      "409": decodeError("ApplyAssistantChange409", ApplyAssistantChange409),
      orElse: unexpectedStatus
    }))
    ),
    "readAssistantConversation": (options: Parameters<TaverneApi["readAssistantConversation"]>[0]) => HttpClientRequest.get("/api/assistant/conversation").pipe(
      HttpClientRequest.setUrlParams({ "scope": options?.params?.["scope"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReadAssistantConversation200),
      orElse: unexpectedStatus
    }))
    ),
    "saveAssistantConversation": (options: Parameters<TaverneApi["saveAssistantConversation"]>[0]) => HttpClientRequest.put("/api/assistant/conversation").pipe(
      HttpClientRequest.setUrlParams({ "scope": options.params?.["scope"] as any }),
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(SaveAssistantConversation200),
      "409": decodeError("SaveAssistantConversation409", SaveAssistantConversation409),
      orElse: unexpectedStatus
    }))
    ),
    "listBackgrounds": (options: Parameters<TaverneApi["listBackgrounds"]>[0]) => HttpClientRequest.get("/api/backgrounds").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListBackgrounds200),
      orElse: unexpectedStatus
    }))
    ),
    "readBackground": (name, options: Parameters<TaverneApi["readBackground"]>[1]) => __makePathRequest(HttpClientRequest.get, [name], () => "/api/backgrounds/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "v": options?.params?.["v"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "200": decodeBinary,
      "404": decodeError("ReadBackground404", ReadBackground404),
      "304": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readBackgroundStream": (name, options) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [name], () => "/api/backgrounds/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.map((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "v": options?.params?.["v"] as any }),
      binaryRequest
    ))
  )),
    "uploadBackground": (name, options: Parameters<TaverneApi["uploadBackground"]>[1]) => __makePathRequest(HttpClientRequest.put, [name], () => "/api/backgrounds/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(UploadBackground200),
      "400": decodeError("UploadBackground400", UploadBackground400),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "deleteBackground": (name, options: Parameters<TaverneApi["deleteBackground"]>[1]) => __makePathRequest(HttpClientRequest.delete, [name], () => "/api/backgrounds/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "404": decodeError("DeleteBackground404", DeleteBackground404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "renameBackground": (name, options: Parameters<TaverneApi["renameBackground"]>[1]) => __makePathRequest(HttpClientRequest.post, [name], () => "/api/backgrounds/" + __encodePathParam("name", name, "simple", false) + "/rename").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(RenameBackground200),
      "400": decodeError("RenameBackground400", RenameBackground400),
      "404": decodeError("RenameBackground404", RenameBackground404),
      "409": decodeError("RenameBackground409", RenameBackground409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readBackgroundThumbnail": (name, options: Parameters<TaverneApi["readBackgroundThumbnail"]>[1]) => __makePathRequest(HttpClientRequest.get, [name], () => "/api/backgrounds/" + __encodePathParam("name", name, "simple", false) + "/thumbnail").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "v": options?.params?.["v"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "200": decodeBinary,
      "404": decodeError("ReadBackgroundThumbnail404", ReadBackgroundThumbnail404),
      "304": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readBackgroundThumbnailStream": (name, options) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [name], () => "/api/backgrounds/" + __encodePathParam("name", name, "simple", false) + "/thumbnail").pipe(
    Effect.map((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "v": options?.params?.["v"] as any }),
      binaryRequest
    ))
  )),
    "showCachingSettings": (options: Parameters<TaverneApi["showCachingSettings"]>[0]) => HttpClientRequest.get("/api/caching/settings").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ShowCachingSettings200),
      orElse: unexpectedStatus
    }))
    ),
    "changeCachingSettings": (options: Parameters<TaverneApi["changeCachingSettings"]>[0]) => HttpClientRequest.put("/api/caching/settings").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ChangeCachingSettings200),
      "400": decodeError("ChangeCachingSettings400", ChangeCachingSettings400),
      orElse: unexpectedStatus
    }))
    ),
    "captionPicture": (options: Parameters<TaverneApi["captionPicture"]>[0]) => HttpClientRequest.post("/api/caption").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(CaptionPicture200),
      "400": decodeError("CaptionPicture400", CaptionPicture400),
      "502": decodeError("CaptionPicture502", CaptionPicture502),
      orElse: unexpectedStatus
    }))
    ),
    "showCaptionSettings": (options: Parameters<TaverneApi["showCaptionSettings"]>[0]) => HttpClientRequest.get("/api/caption/settings").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ShowCaptionSettings200),
      orElse: unexpectedStatus
    }))
    ),
    "changeCaptionSettings": (options: Parameters<TaverneApi["changeCaptionSettings"]>[0]) => HttpClientRequest.put("/api/caption/settings").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ChangeCaptionSettings200),
      "400": decodeError("ChangeCaptionSettings400", ChangeCaptionSettings400),
      orElse: unexpectedStatus
    }))
    ),
    "listCharacters": (options: Parameters<TaverneApi["listCharacters"]>[0]) => HttpClientRequest.get("/api/characters").pipe(
      HttpClientRequest.setUrlParams({ "search": options?.params?.["search"] as any, "tag": options?.params?.["tag"] as any, "tag_id": options?.params?.["tag_id"] as any, "favourite": options?.params?.["favourite"] as any, "sort": options?.params?.["sort"] as any, "direction": options?.params?.["direction"] as any, "offset": options?.params?.["offset"] as any, "limit": options?.params?.["limit"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListCharacters200),
      "400": decodeError("ListCharacters400", ListCharacters400),
      orElse: unexpectedStatus
    }))
    ),
    "createCharacter": (options: Parameters<TaverneApi["createCharacter"]>[0]) => HttpClientRequest.post("/api/characters").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(CreateCharacter201),
      "400": decodeError("CreateCharacter400", CreateCharacter400),
      orElse: unexpectedStatus
    }))
    ),
    "deleteCharacters": (options: Parameters<TaverneApi["deleteCharacters"]>[0]) => HttpClientRequest.delete("/api/characters").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("DeleteCharacters404", DeleteCharacters404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ),
    "importCharacter": (options: Parameters<TaverneApi["importCharacter"]>[0]) => HttpClientRequest.post("/api/characters/import").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ImportCharacter201),
      "400": decodeError("ImportCharacter400", ImportCharacter400),
      orElse: unexpectedStatus
    }))
    ),
    "importCharacterUrl": (options: Parameters<TaverneApi["importCharacterUrl"]>[0]) => HttpClientRequest.post("/api/characters/import-url").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ImportCharacterUrl201),
      "400": decodeError("ImportCharacterUrl400", ImportCharacterUrl400),
      "502": decodeError("ImportCharacterUrl502", ImportCharacterUrl502),
      orElse: unexpectedStatus
    }))
    ),
    "readCharacter": (card, options: Parameters<TaverneApi["readCharacter"]>[1]) => __makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReadCharacter200),
      "404": decodeError("ReadCharacter404", ReadCharacter404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "deleteCharacter": (card, options: Parameters<TaverneApi["deleteCharacter"]>[1]) => __makePathRequest(HttpClientRequest.delete, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "chats": options?.params?.["chats"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "404": decodeError("DeleteCharacter404", DeleteCharacter404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "changeCharacter": (card, options: Parameters<TaverneApi["changeCharacter"]>[1]) => __makePathRequest(HttpClientRequest.patch, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ChangeCharacter200),
      "400": decodeError("ChangeCharacter400", ChangeCharacter400),
      "404": decodeError("ChangeCharacter404", ChangeCharacter404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "listBackups": (card, options: Parameters<TaverneApi["listBackups"]>[1]) => __makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/backups").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListBackups200),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "restoreBackup": (card, backup, options: Parameters<TaverneApi["restoreBackup"]>[2]) => __makePathRequest(HttpClientRequest.post, [card, backup], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/backups/" + __encodePathParam("backup", backup, "simple", false) + "/restore").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(RestoreBackup201),
      "404": decodeError("RestoreBackup404", RestoreBackup404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "listChats": (card, options: Parameters<TaverneApi["listChats"]>[1]) => __makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListChats200),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "createChat": (card, options: Parameters<TaverneApi["createChat"]>[1]) => __makePathRequest(HttpClientRequest.post, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(CreateChat201),
      "400": decodeError("CreateChat400", CreateChat400),
      "404": decodeError("CreateChat404", CreateChat404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readChat": (card, chat, options: Parameters<TaverneApi["readChat"]>[2]) => __makePathRequest(HttpClientRequest.get, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "before": options?.params?.["before"] as any, "limit": options?.params?.["limit"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReadChat200),
      "404": decodeError("ReadChat404", ReadChat404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "deleteChat": (card, chat, options: Parameters<TaverneApi["deleteChat"]>[2]) => __makePathRequest(HttpClientRequest.delete, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "revision": options.params["revision"] as any }),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("DeleteChat404", DeleteChat404),
      "409": decodeError("DeleteChat409", DeleteChat409),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "lockChatBackground": (card, chat, options: Parameters<TaverneApi["lockChatBackground"]>[2]) => __makePathRequest(HttpClientRequest.put, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/background").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("LockChatBackground404", LockChatBackground404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "listChatDataBank": (card, chat, options: Parameters<TaverneApi["listChatDataBank"]>[2]) => __makePathRequest(HttpClientRequest.get, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/data-bank").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListChatDataBank200),
      "404": decodeError("ListChatDataBank404", ListChatDataBank404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "addChatDataBank": (card, chat, options: Parameters<TaverneApi["addChatDataBank"]>[2]) => __makePathRequest(HttpClientRequest.post, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/data-bank").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(AddChatDataBank200),
      "400": decodeError("AddChatDataBank400", AddChatDataBank400),
      "404": decodeError("AddChatDataBank404", AddChatDataBank404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "removeChatDataBank": (card, chat, options: Parameters<TaverneApi["removeChatDataBank"]>[2]) => __makePathRequest(HttpClientRequest.delete, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/data-bank").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "url": options.params["url"] as any }),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("RemoveChatDataBank404", RemoveChatDataBank404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "exportChat": (card, chat, options: Parameters<TaverneApi["exportChat"]>[2]) => __makePathRequest(HttpClientRequest.get, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/export").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "format": options?.params?.["format"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeBinary,
      "404": decodeError("ExportChat404", ExportChat404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "exportChatStream": (card, chat, options) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/export").pipe(
    Effect.map((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "format": options?.params?.["format"] as any }),
      binaryRequest
    ))
  )),
    "classifyExpression": (card, chat, options: Parameters<TaverneApi["classifyExpression"]>[2]) => __makePathRequest(HttpClientRequest.post, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/expression").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ClassifyExpression200),
      "400": decodeError("ClassifyExpression400", ClassifyExpression400),
      "404": decodeError("ClassifyExpression404", ClassifyExpression404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "convertChatToGroup": (card, chat, options: Parameters<TaverneApi["convertChatToGroup"]>[2]) => __makePathRequest(HttpClientRequest.post, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/group").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ConvertChatToGroup201),
      "404": decodeError("ConvertChatToGroup404", ConvertChatToGroup404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "drawImage": (card, chat, options: Parameters<TaverneApi["drawImage"]>[2]) => __makePathRequest(HttpClientRequest.post, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/image").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(DrawImage201),
      "400": decodeError("DrawImage400", DrawImage400),
      "404": decodeError("DrawImage404", DrawImage404),
      "502": decodeError("DrawImage502", DrawImage502),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "appendMessage": (card, chat, options: Parameters<TaverneApi["appendMessage"]>[2]) => __makePathRequest(HttpClientRequest.post, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/messages").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(AppendMessage201),
      "400": decodeError("AppendMessage400", AppendMessage400),
      "404": decodeError("AppendMessage404", AppendMessage404),
      "409": decodeError("AppendMessage409", AppendMessage409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "editMessage": (card, chat, index, options: Parameters<TaverneApi["editMessage"]>[3]) => __makePathRequest(HttpClientRequest.put, [card, chat, index], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/messages/" + __encodePathParam("index", index, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(EditMessage200),
      "404": decodeError("EditMessage404", EditMessage404),
      "409": decodeError("EditMessage409", EditMessage409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "deleteMessage": (card, chat, index, options: Parameters<TaverneApi["deleteMessage"]>[3]) => __makePathRequest(HttpClientRequest.delete, [card, chat, index], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/messages/" + __encodePathParam("index", index, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "revision": options.params["revision"] as any, "from": options.params["from"] as any }),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(DeleteMessage200),
      "404": decodeError("DeleteMessage404", DeleteMessage404),
      "409": decodeError("DeleteMessage409", DeleteMessage409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "branchChat": (card, chat, index, options: Parameters<TaverneApi["branchChat"]>[3]) => __makePathRequest(HttpClientRequest.post, [card, chat, index], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/messages/" + __encodePathParam("index", index, "simple", false) + "/branches").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(BranchChat201),
      "400": decodeError("BranchChat400", BranchChat400),
      "404": decodeError("BranchChat404", BranchChat404),
      "409": decodeError("BranchChat409", BranchChat409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "checkpointChat": (card, chat, index, options: Parameters<TaverneApi["checkpointChat"]>[3]) => __makePathRequest(HttpClientRequest.post, [card, chat, index], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/messages/" + __encodePathParam("index", index, "simple", false) + "/checkpoint").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(CheckpointChat201),
      "400": decodeError("CheckpointChat400", CheckpointChat400),
      "404": decodeError("CheckpointChat404", CheckpointChat404),
      "409": decodeError("CheckpointChat409", CheckpointChat409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "hideMessage": (card, chat, index, options: Parameters<TaverneApi["hideMessage"]>[3]) => __makePathRequest(HttpClientRequest.put, [card, chat, index], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/messages/" + __encodePathParam("index", index, "simple", false) + "/hidden").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(HideMessage200),
      "404": decodeError("HideMessage404", HideMessage404),
      "409": decodeError("HideMessage409", HideMessage409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "pickSwipe": (card, chat, index, options: Parameters<TaverneApi["pickSwipe"]>[3]) => __makePathRequest(HttpClientRequest.put, [card, chat, index], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/messages/" + __encodePathParam("index", index, "simple", false) + "/swipe").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(PickSwipe200),
      "400": decodeError("PickSwipe400", PickSwipe400),
      "404": decodeError("PickSwipe404", PickSwipe404),
      "409": decodeError("PickSwipe409", PickSwipe409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "addSwipe": (card, chat, index, options: Parameters<TaverneApi["addSwipe"]>[3]) => __makePathRequest(HttpClientRequest.post, [card, chat, index], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/messages/" + __encodePathParam("index", index, "simple", false) + "/swipes").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(AddSwipe201),
      "400": decodeError("AddSwipe400", AddSwipe400),
      "404": decodeError("AddSwipe404", AddSwipe404),
      "409": decodeError("AddSwipe409", AddSwipe409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "translateMessage": (card, chat, index, options: Parameters<TaverneApi["translateMessage"]>[3]) => __makePathRequest(HttpClientRequest.post, [card, chat, index], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/messages/" + __encodePathParam("index", index, "simple", false) + "/translation").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(TranslateMessage200),
      "400": decodeError("TranslateMessage400", TranslateMessage400),
      "404": decodeError("TranslateMessage404", TranslateMessage404),
      "409": decodeError("TranslateMessage409", TranslateMessage409),
      "502": decodeError("TranslateMessage502", TranslateMessage502),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "clearMessageTranslation": (card, chat, index, options: Parameters<TaverneApi["clearMessageTranslation"]>[3]) => __makePathRequest(HttpClientRequest.delete, [card, chat, index], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/messages/" + __encodePathParam("index", index, "simple", false) + "/translation").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "revision": options.params["revision"] as any }),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ClearMessageTranslation200),
      "404": decodeError("ClearMessageTranslation404", ClearMessageTranslation404),
      "409": decodeError("ClearMessageTranslation409", ClearMessageTranslation409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "renameChat": (card, chat, options: Parameters<TaverneApi["renameChat"]>[2]) => __makePathRequest(HttpClientRequest.put, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/name").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(RenameChat200),
      "400": decodeError("RenameChat400", RenameChat400),
      "404": decodeError("RenameChat404", RenameChat404),
      "409": decodeError("RenameChat409", RenameChat409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "setChatNote": (card, chat, options: Parameters<TaverneApi["setChatNote"]>[2]) => __makePathRequest(HttpClientRequest.put, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/note").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(SetChatNote200),
      "404": decodeError("SetChatNote404", SetChatNote404),
      "409": decodeError("SetChatNote409", SetChatNote409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "chatOpened": (card, chat, options: Parameters<TaverneApi["chatOpened"]>[2]) => __makePathRequest(HttpClientRequest.post, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/opened").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ChatOpened200),
      "404": decodeError("ChatOpened404", ChatOpened404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "lockChatPersona": (card, chat, options: Parameters<TaverneApi["lockChatPersona"]>[2]) => __makePathRequest(HttpClientRequest.put, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/persona").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("LockChatPersona404", LockChatPersona404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readChatQuickReplies": (card, chat, options: Parameters<TaverneApi["readChatQuickReplies"]>[2]) => __makePathRequest(HttpClientRequest.get, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/quick-replies").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReadChatQuickReplies200),
      "404": decodeError("ReadChatQuickReplies404", ReadChatQuickReplies404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "pickChatQuickReplies": (card, chat, options: Parameters<TaverneApi["pickChatQuickReplies"]>[2]) => __makePathRequest(HttpClientRequest.put, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/quick-replies").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("PickChatQuickReplies404", PickChatQuickReplies404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "reply": (card, chat, options: Parameters<TaverneApi["reply"]>[2]) => __makePathRequest(HttpClientRequest.post, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/reply").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "400": decodeError("Reply400", Reply400),
      "404": decodeError("Reply404", Reply404),
      "409": decodeError("Reply409", Reply409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "replySse": (card, chat, options) => Stream.unwrap(__makePathRequest(HttpClientRequest.post, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/reply").pipe(
    Effect.map((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      sseRequest(Reply200Sse)
    ))
  )),
    "stopReply": (card, chat, options: Parameters<TaverneApi["stopReply"]>[2]) => __makePathRequest(HttpClientRequest.delete, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/reply").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "404": decodeError("StopReply404", StopReply404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "replyPrompt": (card, chat, options: Parameters<TaverneApi["replyPrompt"]>[2]) => __makePathRequest(HttpClientRequest.post, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/reply/prompt").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReplyPrompt200),
      "400": decodeError("ReplyPrompt400", ReplyPrompt400),
      "404": decodeError("ReplyPrompt404", ReplyPrompt404),
      "409": decodeError("ReplyPrompt409", ReplyPrompt409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "runScript": (card, chat, options: Parameters<TaverneApi["runScript"]>[2]) => __makePathRequest(HttpClientRequest.post, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/script").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("RunScript404", RunScript404),
      "409": decodeError("RunScript409", RunScript409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "runScriptSse": (card, chat, options) => Stream.unwrap(__makePathRequest(HttpClientRequest.post, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/script").pipe(
    Effect.map((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      sseRequest(RunScript200Sse)
    ))
  )),
    "answerScriptEffect": (card, chat, ticket, options: Parameters<TaverneApi["answerScriptEffect"]>[3]) => __makePathRequest(HttpClientRequest.post, [card, chat, ticket], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/script/answers/" + __encodePathParam("ticket", ticket, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("AnswerScriptEffect404", AnswerScriptEffect404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "showSummary": (card, chat, options: Parameters<TaverneApi["showSummary"]>[2]) => __makePathRequest(HttpClientRequest.get, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/summary").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ShowSummary200),
      "404": decodeError("ShowSummary404", ShowSummary404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "writeSummary": (card, chat, options: Parameters<TaverneApi["writeSummary"]>[2]) => __makePathRequest(HttpClientRequest.put, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/summary").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(WriteSummary200),
      "404": decodeError("WriteSummary404", WriteSummary404),
      "409": decodeError("WriteSummary409", WriteSummary409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "summarize": (card, chat, options: Parameters<TaverneApi["summarize"]>[2]) => __makePathRequest(HttpClientRequest.post, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/summary").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "model": options?.params?.["model"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(Summarize200),
      "400": decodeError("Summarize400", Summarize400),
      "404": decodeError("Summarize404", Summarize404),
      "409": decodeError("Summarize409", Summarize409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "restoreSummary": (card, chat, options: Parameters<TaverneApi["restoreSummary"]>[2]) => __makePathRequest(HttpClientRequest.delete, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/summary").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "revision": options.params["revision"] as any }),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(RestoreSummary200),
      "404": decodeError("RestoreSummary404", RestoreSummary404),
      "409": decodeError("RestoreSummary409", RestoreSummary409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "linkChatWorld": (card, chat, options: Parameters<TaverneApi["linkChatWorld"]>[2]) => __makePathRequest(HttpClientRequest.put, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/world").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("LinkChatWorld404", LinkChatWorld404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "listCharacterDataBank": (card, options: Parameters<TaverneApi["listCharacterDataBank"]>[1]) => __makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/data-bank").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListCharacterDataBank200),
      "404": decodeError("ListCharacterDataBank404", ListCharacterDataBank404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "addCharacterDataBank": (card, options: Parameters<TaverneApi["addCharacterDataBank"]>[1]) => __makePathRequest(HttpClientRequest.post, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/data-bank").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(AddCharacterDataBank200),
      "400": decodeError("AddCharacterDataBank400", AddCharacterDataBank400),
      "404": decodeError("AddCharacterDataBank404", AddCharacterDataBank404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "removeCharacterDataBank": (card, options: Parameters<TaverneApi["removeCharacterDataBank"]>[1]) => __makePathRequest(HttpClientRequest.delete, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/data-bank").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "url": options.params["url"] as any }),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("RemoveCharacterDataBank404", RemoveCharacterDataBank404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "duplicateCharacter": (card, options: Parameters<TaverneApi["duplicateCharacter"]>[1]) => __makePathRequest(HttpClientRequest.post, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/duplicate").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(DuplicateCharacter201),
      "404": decodeError("DuplicateCharacter404", DuplicateCharacter404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "exportCharacter": (card, options: Parameters<TaverneApi["exportCharacter"]>[1]) => __makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/export").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "format": options?.params?.["format"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeBinary,
      "400": decodeError("ExportCharacter400", ExportCharacter400),
      "404": decodeError("ExportCharacter404", ExportCharacter404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "exportCharacterStream": (card, options) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/export").pipe(
    Effect.map((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "format": options?.params?.["format"] as any }),
      binaryRequest
    ))
  )),
    "importChat": (card, options: Parameters<TaverneApi["importChat"]>[1]) => __makePathRequest(HttpClientRequest.post, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/imports").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ImportChat201),
      "400": decodeError("ImportChat400", ImportChat400),
      "404": decodeError("ImportChat404", ImportChat404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readPicture": (card, options: Parameters<TaverneApi["readPicture"]>[1]) => __makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/picture").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "v": options?.params?.["v"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "200": decodeBinary,
      "404": decodeError("ReadPicture404", ReadPicture404),
      "304": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readPictureStream": (card, options) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/picture").pipe(
    Effect.map((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "v": options?.params?.["v"] as any }),
      binaryRequest
    ))
  )),
    "replacePicture": (card, options: Parameters<TaverneApi["replacePicture"]>[1]) => __makePathRequest(HttpClientRequest.put, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/picture").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "x": options?.params?.["x"] as any, "y": options?.params?.["y"] as any, "width": options?.params?.["width"] as any, "height": options?.params?.["height"] as any, "resize": options?.params?.["resize"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "400": decodeError("ReplacePicture400", ReplacePicture400),
      "404": decodeError("ReplacePicture404", ReplacePicture404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readPortrait": (card, options: Parameters<TaverneApi["readPortrait"]>[1]) => __makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/portrait").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "v": options?.params?.["v"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "200": decodeBinary,
      "404": decodeError("ReadPortrait404", ReadPortrait404),
      "304": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readPortraitStream": (card, options) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/portrait").pipe(
    Effect.map((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "v": options?.params?.["v"] as any }),
      binaryRequest
    ))
  )),
    "readCharacterQuickReplies": (card, options: Parameters<TaverneApi["readCharacterQuickReplies"]>[1]) => __makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/quick-replies").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReadCharacterQuickReplies200),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "pickCharacterQuickReplies": (card, options: Parameters<TaverneApi["pickCharacterQuickReplies"]>[1]) => __makePathRequest(HttpClientRequest.put, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/quick-replies").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "renameCharacter": (card, options: Parameters<TaverneApi["renameCharacter"]>[1]) => __makePathRequest(HttpClientRequest.post, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/rename").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(RenameCharacter200),
      "400": decodeError("RenameCharacter400", RenameCharacter400),
      "404": decodeError("RenameCharacter404", RenameCharacter404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "listSprites": (card, options: Parameters<TaverneApi["listSprites"]>[1]) => __makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/sprites").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListSprites200),
      "404": decodeError("ListSprites404", ListSprites404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "uploadSpritePack": (card, options: Parameters<TaverneApi["uploadSpritePack"]>[1]) => __makePathRequest(HttpClientRequest.post, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/sprites").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(UploadSpritePack200),
      "400": decodeError("UploadSpritePack400", UploadSpritePack400),
      "404": decodeError("UploadSpritePack404", UploadSpritePack404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readSprite": (card, sprite, options: Parameters<TaverneApi["readSprite"]>[2]) => __makePathRequest(HttpClientRequest.get, [card, sprite], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/sprites/" + __encodePathParam("sprite", sprite, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeBinary,
      "404": decodeError("ReadSprite404", ReadSprite404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readSpriteStream": (card, sprite) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [card, sprite], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/sprites/" + __encodePathParam("sprite", sprite, "simple", false) + "").pipe(
    Effect.map((request) => request.pipe(
      binaryRequest
    ))
  )),
    "uploadSprite": (card, sprite, options: Parameters<TaverneApi["uploadSprite"]>[2]) => __makePathRequest(HttpClientRequest.put, [card, sprite], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/sprites/" + __encodePathParam("sprite", sprite, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(UploadSprite200),
      "400": decodeError("UploadSprite400", UploadSprite400),
      "404": decodeError("UploadSprite404", UploadSprite404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "deleteSprite": (card, sprite, options: Parameters<TaverneApi["deleteSprite"]>[2]) => __makePathRequest(HttpClientRequest.delete, [card, sprite], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/sprites/" + __encodePathParam("sprite", sprite, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "404": decodeError("DeleteSprite404", DeleteSprite404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readThumbnail": (card, options: Parameters<TaverneApi["readThumbnail"]>[1]) => __makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/thumbnail").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "v": options?.params?.["v"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "200": decodeBinary,
      "404": decodeError("ReadThumbnail404", ReadThumbnail404),
      "304": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readThumbnailStream": (card, options) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/thumbnail").pipe(
    Effect.map((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "v": options?.params?.["v"] as any }),
      binaryRequest
    ))
  )),
    "linkCharacterWorld": (card, options: Parameters<TaverneApi["linkCharacterWorld"]>[1]) => __makePathRequest(HttpClientRequest.put, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/world").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("LinkCharacterWorld404", LinkCharacterWorld404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "saveCharacterWorld": (card, options: Parameters<TaverneApi["saveCharacterWorld"]>[1]) => __makePathRequest(HttpClientRequest.post, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/world").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(SaveCharacterWorld200),
      "400": decodeError("SaveCharacterWorld400", SaveCharacterWorld400),
      "404": decodeError("SaveCharacterWorld404", SaveCharacterWorld404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "listCharacterWorlds": (card, options: Parameters<TaverneApi["listCharacterWorlds"]>[1]) => __makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/worlds").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListCharacterWorlds200),
      "404": decodeError("ListCharacterWorlds404", ListCharacterWorlds404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "setCharacterWorlds": (card, options: Parameters<TaverneApi["setCharacterWorlds"]>[1]) => __makePathRequest(HttpClientRequest.put, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/worlds").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("SetCharacterWorlds404", SetCharacterWorlds404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "recentChats": (options: Parameters<TaverneApi["recentChats"]>[0]) => HttpClientRequest.get("/api/chats/recent").pipe(
      HttpClientRequest.setUrlParams({ "limit": options?.params?.["limit"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(RecentChats200),
      orElse: unexpectedStatus
    }))
    ),
    "searchChats": (options: Parameters<TaverneApi["searchChats"]>[0]) => HttpClientRequest.get("/api/chats/search").pipe(
      HttpClientRequest.setUrlParams({ "q": options.params["q"] as any, "limit": options.params["limit"] as any, "card": options.params["card"] as any, "group": options.params["group"] as any, "chat": options.params["chat"] as any }),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(SearchChats200),
      "400": decodeError("SearchChats400", SearchChats400),
      orElse: unexpectedStatus
    }))
    ),
    "readConnection": (options: Parameters<TaverneApi["readConnection"]>[0]) => HttpClientRequest.get("/api/connection").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReadConnection200),
      "400": decodeError("ReadConnection400", ReadConnection400),
      orElse: unexpectedStatus
    }))
    ),
    "chooseConnection": (options: Parameters<TaverneApi["chooseConnection"]>[0]) => HttpClientRequest.put("/api/connection").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ChooseConnection200),
      "400": decodeError("ChooseConnection400", ChooseConnection400),
      orElse: unexpectedStatus
    }))
    ),
    "readTextConnection": (options: Parameters<TaverneApi["readTextConnection"]>[0]) => HttpClientRequest.get("/api/connection/text").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReadTextConnection200),
      orElse: unexpectedStatus
    }))
    ),
    "chooseTextConnection": (options: Parameters<TaverneApi["chooseTextConnection"]>[0]) => HttpClientRequest.put("/api/connection/text").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ChooseTextConnection200),
      "400": decodeError("ChooseTextConnection400", ChooseTextConnection400),
      "404": decodeError("ChooseTextConnection404", ChooseTextConnection404),
      orElse: unexpectedStatus
    }))
    ),
    "readTextTemplate": (kind, name, options: Parameters<TaverneApi["readTextTemplate"]>[2]) => __makePathRequest(HttpClientRequest.get, [kind, name], () => "/api/connection/text/templates/" + __encodePathParam("kind", kind, "simple", false) + "/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReadTextTemplate200),
      "400": decodeError("ReadTextTemplate400", ReadTextTemplate400),
      "404": decodeError("ReadTextTemplate404", ReadTextTemplate404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "listGlobalDataBank": (options: Parameters<TaverneApi["listGlobalDataBank"]>[0]) => HttpClientRequest.get("/api/data-bank").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListGlobalDataBank200),
      orElse: unexpectedStatus
    }))
    ),
    "addGlobalDataBank": (options: Parameters<TaverneApi["addGlobalDataBank"]>[0]) => HttpClientRequest.post("/api/data-bank").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(AddGlobalDataBank200),
      "400": decodeError("AddGlobalDataBank400", AddGlobalDataBank400),
      orElse: unexpectedStatus
    }))
    ),
    "removeGlobalDataBank": (options: Parameters<TaverneApi["removeGlobalDataBank"]>[0]) => HttpClientRequest.delete("/api/data-bank").pipe(
      HttpClientRequest.setUrlParams({ "url": options.params["url"] as any }),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("RemoveGlobalDataBank404", RemoveGlobalDataBank404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ),
    "switchDataBank": (options: Parameters<TaverneApi["switchDataBank"]>[0]) => HttpClientRequest.put("/api/data-bank/disabled").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ),
    "discoverDeck": (options: Parameters<TaverneApi["discoverDeck"]>[0]) => HttpClientRequest.post("/api/discover/deck").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(DiscoverDeck200),
      "400": decodeError("DiscoverDeck400", DiscoverDeck400),
      orElse: unexpectedStatus
    }))
    ),
    "startDiscoverEmbed": (options: Parameters<TaverneApi["startDiscoverEmbed"]>[0]) => HttpClientRequest.post("/api/discover/embed").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(StartDiscoverEmbed200),
      "400": decodeError("StartDiscoverEmbed400", StartDiscoverEmbed400),
      "409": decodeError("StartDiscoverEmbed409", StartDiscoverEmbed409),
      orElse: unexpectedStatus
    }))
    ),
    "recordDiscoverEvent": (options: Parameters<TaverneApi["recordDiscoverEvent"]>[0]) => HttpClientRequest.post("/api/discover/events").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(RecordDiscoverEvent200),
      "400": decodeError("RecordDiscoverEvent400", RecordDiscoverEvent400),
      orElse: unexpectedStatus
    }))
    ),
    "undoDiscoverEvent": (id, options: Parameters<TaverneApi["undoDiscoverEvent"]>[1]) => __makePathRequest(HttpClientRequest.post, [id], () => "/api/discover/events/" + __encodePathParam("id", id, "simple", false) + "/undo").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(UndoDiscoverEvent200),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "cancelDiscoverJob": (options: Parameters<TaverneApi["cancelDiscoverJob"]>[0]) => HttpClientRequest.post("/api/discover/jobs/cancel").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(CancelDiscoverJob200),
      orElse: unexpectedStatus
    }))
    ),
    "resetDiscoverEvents": (options: Parameters<TaverneApi["resetDiscoverEvents"]>[0]) => HttpClientRequest.post("/api/discover/reset").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ResetDiscoverEvents200),
      orElse: unexpectedStatus
    }))
    ),
    "startDiscoverRetag": (options: Parameters<TaverneApi["startDiscoverRetag"]>[0]) => HttpClientRequest.post("/api/discover/retag").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(StartDiscoverRetag200),
      "400": decodeError("StartDiscoverRetag400", StartDiscoverRetag400),
      "409": decodeError("StartDiscoverRetag409", StartDiscoverRetag409),
      orElse: unexpectedStatus
    }))
    ),
    "discoverStatus": (options: Parameters<TaverneApi["discoverStatus"]>[0]) => HttpClientRequest.get("/api/discover/status").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(DiscoverStatus200),
      orElse: unexpectedStatus
    }))
    ),
    "events": (options: Parameters<TaverneApi["events"]>[0]) => HttpClientRequest.get("/api/events").pipe(
      HttpClientRequest.setHeaders({ "Last-Event-ID": options?.params?.["Last-Event-ID"] ?? undefined }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      orElse: unexpectedStatus
    }))
    ),
    "eventsSse": (options) => HttpClientRequest.get("/api/events").pipe(
      HttpClientRequest.setHeaders({ "Last-Event-ID": options?.params?.["Last-Event-ID"] ?? undefined }),
      sseRequest(Events200Sse)
    ),
    "showExpressionSettings": (options: Parameters<TaverneApi["showExpressionSettings"]>[0]) => HttpClientRequest.get("/api/expressions/settings").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ShowExpressionSettings200),
      orElse: unexpectedStatus
    }))
    ),
    "changeExpressionSettings": (options: Parameters<TaverneApi["changeExpressionSettings"]>[0]) => HttpClientRequest.put("/api/expressions/settings").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ChangeExpressionSettings200),
      "400": decodeError("ChangeExpressionSettings400", ChangeExpressionSettings400),
      orElse: unexpectedStatus
    }))
    ),
    "listGroups": (options: Parameters<TaverneApi["listGroups"]>[0]) => HttpClientRequest.get("/api/groups").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListGroups200),
      orElse: unexpectedStatus
    }))
    ),
    "createGroup": (options: Parameters<TaverneApi["createGroup"]>[0]) => HttpClientRequest.post("/api/groups").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(CreateGroup201),
      "400": decodeError("CreateGroup400", CreateGroup400),
      orElse: unexpectedStatus
    }))
    ),
    "getGroup": (group, options: Parameters<TaverneApi["getGroup"]>[1]) => __makePathRequest(HttpClientRequest.get, [group], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(GetGroup200),
      "404": decodeError("GetGroup404", GetGroup404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "saveGroup": (group, options: Parameters<TaverneApi["saveGroup"]>[1]) => __makePathRequest(HttpClientRequest.put, [group], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(SaveGroup200),
      "400": decodeError("SaveGroup400", SaveGroup400),
      "404": decodeError("SaveGroup404", SaveGroup404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "deleteGroup": (group, options: Parameters<TaverneApi["deleteGroup"]>[1]) => __makePathRequest(HttpClientRequest.delete, [group], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "404": decodeError("DeleteGroup404", DeleteGroup404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "listGroupChats": (group, options: Parameters<TaverneApi["listGroupChats"]>[1]) => __makePathRequest(HttpClientRequest.get, [group], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListGroupChats200),
      "404": decodeError("ListGroupChats404", ListGroupChats404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "startGroupChat": (group, options: Parameters<TaverneApi["startGroupChat"]>[1]) => __makePathRequest(HttpClientRequest.post, [group], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(StartGroupChat201),
      "404": decodeError("StartGroupChat404", StartGroupChat404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readGroupChat": (group, chat, options: Parameters<TaverneApi["readGroupChat"]>[2]) => __makePathRequest(HttpClientRequest.get, [group, chat], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "before": options?.params?.["before"] as any, "limit": options?.params?.["limit"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReadGroupChat200),
      "404": decodeError("ReadGroupChat404", ReadGroupChat404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "deleteGroupChat": (group, chat, options: Parameters<TaverneApi["deleteGroupChat"]>[2]) => __makePathRequest(HttpClientRequest.delete, [group, chat], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "404": decodeError("DeleteGroupChat404", DeleteGroupChat404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "openGroupChat": (group, chat, options: Parameters<TaverneApi["openGroupChat"]>[2]) => __makePathRequest(HttpClientRequest.put, [group, chat], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/current").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "404": decodeError("OpenGroupChat404", OpenGroupChat404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "appendGroupMessage": (group, chat, options: Parameters<TaverneApi["appendGroupMessage"]>[2]) => __makePathRequest(HttpClientRequest.post, [group, chat], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/messages").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(AppendGroupMessage201),
      "400": decodeError("AppendGroupMessage400", AppendGroupMessage400),
      "404": decodeError("AppendGroupMessage404", AppendGroupMessage404),
      "409": decodeError("AppendGroupMessage409", AppendGroupMessage409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "editGroupMessage": (group, chat, index, options: Parameters<TaverneApi["editGroupMessage"]>[3]) => __makePathRequest(HttpClientRequest.put, [group, chat, index], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/messages/" + __encodePathParam("index", index, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(EditGroupMessage200),
      "404": decodeError("EditGroupMessage404", EditGroupMessage404),
      "409": decodeError("EditGroupMessage409", EditGroupMessage409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "deleteGroupMessage": (group, chat, index, options: Parameters<TaverneApi["deleteGroupMessage"]>[3]) => __makePathRequest(HttpClientRequest.delete, [group, chat, index], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/messages/" + __encodePathParam("index", index, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "revision": options.params["revision"] as any, "from": options.params["from"] as any }),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(DeleteGroupMessage200),
      "404": decodeError("DeleteGroupMessage404", DeleteGroupMessage404),
      "409": decodeError("DeleteGroupMessage409", DeleteGroupMessage409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "hideGroupMessage": (group, chat, index, options: Parameters<TaverneApi["hideGroupMessage"]>[3]) => __makePathRequest(HttpClientRequest.put, [group, chat, index], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/messages/" + __encodePathParam("index", index, "simple", false) + "/hidden").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(HideGroupMessage200),
      "404": decodeError("HideGroupMessage404", HideGroupMessage404),
      "409": decodeError("HideGroupMessage409", HideGroupMessage409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "pickGroupSwipe": (group, chat, index, options: Parameters<TaverneApi["pickGroupSwipe"]>[3]) => __makePathRequest(HttpClientRequest.put, [group, chat, index], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/messages/" + __encodePathParam("index", index, "simple", false) + "/swipe").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(PickGroupSwipe200),
      "400": decodeError("PickGroupSwipe400", PickGroupSwipe400),
      "404": decodeError("PickGroupSwipe404", PickGroupSwipe404),
      "409": decodeError("PickGroupSwipe409", PickGroupSwipe409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "addGroupSwipe": (group, chat, index, options: Parameters<TaverneApi["addGroupSwipe"]>[3]) => __makePathRequest(HttpClientRequest.post, [group, chat, index], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/messages/" + __encodePathParam("index", index, "simple", false) + "/swipes").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(AddGroupSwipe201),
      "400": decodeError("AddGroupSwipe400", AddGroupSwipe400),
      "404": decodeError("AddGroupSwipe404", AddGroupSwipe404),
      "409": decodeError("AddGroupSwipe409", AddGroupSwipe409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "renameGroupChat": (group, chat, options: Parameters<TaverneApi["renameGroupChat"]>[2]) => __makePathRequest(HttpClientRequest.put, [group, chat], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/name").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(RenameGroupChat200),
      "400": decodeError("RenameGroupChat400", RenameGroupChat400),
      "404": decodeError("RenameGroupChat404", RenameGroupChat404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "setGroupChatNote": (group, chat, options: Parameters<TaverneApi["setGroupChatNote"]>[2]) => __makePathRequest(HttpClientRequest.put, [group, chat], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/note").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(SetGroupChatNote200),
      "404": decodeError("SetGroupChatNote404", SetGroupChatNote404),
      "409": decodeError("SetGroupChatNote409", SetGroupChatNote409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "groupReply": (group, chat, options: Parameters<TaverneApi["groupReply"]>[2]) => __makePathRequest(HttpClientRequest.post, [group, chat], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/reply").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "400": decodeError("GroupReply400", GroupReply400),
      "404": decodeError("GroupReply404", GroupReply404),
      "409": decodeError("GroupReply409", GroupReply409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "groupReplySse": (group, chat, options) => Stream.unwrap(__makePathRequest(HttpClientRequest.post, [group, chat], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/reply").pipe(
    Effect.map((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      sseRequest(GroupReply200Sse)
    ))
  )),
    "stopGroupReply": (group, chat, options: Parameters<TaverneApi["stopGroupReply"]>[2]) => __makePathRequest(HttpClientRequest.delete, [group, chat], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/reply").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "404": decodeError("StopGroupReply404", StopGroupReply404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "groupReplyPrompt": (group, chat, options: Parameters<TaverneApi["groupReplyPrompt"]>[2]) => __makePathRequest(HttpClientRequest.post, [group, chat], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/reply/prompt").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(GroupReplyPrompt200),
      "400": decodeError("GroupReplyPrompt400", GroupReplyPrompt400),
      "404": decodeError("GroupReplyPrompt404", GroupReplyPrompt404),
      "409": decodeError("GroupReplyPrompt409", GroupReplyPrompt409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "showGroupSummary": (group, chat, options: Parameters<TaverneApi["showGroupSummary"]>[2]) => __makePathRequest(HttpClientRequest.get, [group, chat], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/summary").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ShowGroupSummary200),
      "404": decodeError("ShowGroupSummary404", ShowGroupSummary404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "writeGroupSummary": (group, chat, options: Parameters<TaverneApi["writeGroupSummary"]>[2]) => __makePathRequest(HttpClientRequest.put, [group, chat], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/summary").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(WriteGroupSummary200),
      "404": decodeError("WriteGroupSummary404", WriteGroupSummary404),
      "409": decodeError("WriteGroupSummary409", WriteGroupSummary409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "summarizeGroup": (group, chat, options: Parameters<TaverneApi["summarizeGroup"]>[2]) => __makePathRequest(HttpClientRequest.post, [group, chat], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/summary").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "model": options?.params?.["model"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(SummarizeGroup200),
      "400": decodeError("SummarizeGroup400", SummarizeGroup400),
      "404": decodeError("SummarizeGroup404", SummarizeGroup404),
      "409": decodeError("SummarizeGroup409", SummarizeGroup409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "restoreGroupSummary": (group, chat, options: Parameters<TaverneApi["restoreGroupSummary"]>[2]) => __makePathRequest(HttpClientRequest.delete, [group, chat], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/summary").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "revision": options.params["revision"] as any }),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(RestoreGroupSummary200),
      "404": decodeError("RestoreGroupSummary404", RestoreGroupSummary404),
      "409": decodeError("RestoreGroupSummary409", RestoreGroupSummary409),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "linkGroupChatWorld": (group, chat, options: Parameters<TaverneApi["linkGroupChatWorld"]>[2]) => __makePathRequest(HttpClientRequest.put, [group, chat], () => "/api/groups/" + __encodePathParam("group", group, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/world").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("LinkGroupChatWorld404", LinkGroupChatWorld404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "health": (options: Parameters<TaverneApi["health"]>[0]) => HttpClientRequest.get("/api/health").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(Health200),
      orElse: unexpectedStatus
    }))
    ),
    "listImageModels": (options: Parameters<TaverneApi["listImageModels"]>[0]) => HttpClientRequest.get("/api/images/models").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListImageModels200),
      "400": decodeError("ListImageModels400", ListImageModels400),
      "502": decodeError("ListImageModels502", ListImageModels502),
      orElse: unexpectedStatus
    }))
    ),
    "showImageSettings": (options: Parameters<TaverneApi["showImageSettings"]>[0]) => HttpClientRequest.get("/api/images/settings").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ShowImageSettings200),
      orElse: unexpectedStatus
    }))
    ),
    "changeImageSettings": (options: Parameters<TaverneApi["changeImageSettings"]>[0]) => HttpClientRequest.put("/api/images/settings").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ChangeImageSettings200),
      "400": decodeError("ChangeImageSettings400", ChangeImageSettings400),
      orElse: unexpectedStatus
    }))
    ),
    "listKeys": (options: Parameters<TaverneApi["listKeys"]>[0]) => HttpClientRequest.get("/api/keys").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListKeys200),
      orElse: unexpectedStatus
    }))
    ),
    "finishOpenRouterOAuth": (options: Parameters<TaverneApi["finishOpenRouterOAuth"]>[0]) => HttpClientRequest.post("/api/keys/openrouter/oauth/exchange").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(FinishOpenRouterOAuth200),
      "400": decodeError("FinishOpenRouterOAuth400", FinishOpenRouterOAuth400),
      "502": decodeError("FinishOpenRouterOAuth502", FinishOpenRouterOAuth502),
      orElse: unexpectedStatus
    }))
    ),
    "startOpenRouterOAuth": (options: Parameters<TaverneApi["startOpenRouterOAuth"]>[0]) => HttpClientRequest.post("/api/keys/openrouter/oauth/start").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(StartOpenRouterOAuth200),
      "400": decodeError("StartOpenRouterOAuth400", StartOpenRouterOAuth400),
      orElse: unexpectedStatus
    }))
    ),
    "showKeys": (provider, options: Parameters<TaverneApi["showKeys"]>[1]) => __makePathRequest(HttpClientRequest.get, [provider], () => "/api/keys/" + __encodePathParam("provider", provider, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ShowKeys200),
      "404": decodeError("ShowKeys404", ShowKeys404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "addKey": (provider, options: Parameters<TaverneApi["addKey"]>[1]) => __makePathRequest(HttpClientRequest.put, [provider], () => "/api/keys/" + __encodePathParam("provider", provider, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(AddKey200),
      "400": decodeError("AddKey400", AddKey400),
      "404": decodeError("AddKey404", AddKey404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "clearKey": (provider, options: Parameters<TaverneApi["clearKey"]>[1]) => __makePathRequest(HttpClientRequest.delete, [provider], () => "/api/keys/" + __encodePathParam("provider", provider, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ClearKey200),
      "404": decodeError("ClearKey404", ClearKey404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "removeKey": (provider, id, options: Parameters<TaverneApi["removeKey"]>[2]) => __makePathRequest(HttpClientRequest.delete, [provider, id], () => "/api/keys/" + __encodePathParam("provider", provider, "simple", false) + "/" + __encodePathParam("id", id, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(RemoveKey200),
      "404": decodeError("RemoveKey404", RemoveKey404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "pickKey": (provider, id, options: Parameters<TaverneApi["pickKey"]>[2]) => __makePathRequest(HttpClientRequest.put, [provider, id], () => "/api/keys/" + __encodePathParam("provider", provider, "simple", false) + "/" + __encodePathParam("id", id, "simple", false) + "/active").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(PickKey200),
      "404": decodeError("PickKey404", PickKey404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "showExternalMedia": (options: Parameters<TaverneApi["showExternalMedia"]>[0]) => HttpClientRequest.get("/api/media/external").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ShowExternalMedia200),
      orElse: unexpectedStatus
    }))
    ),
    "switchExternalMedia": (options: Parameters<TaverneApi["switchExternalMedia"]>[0]) => HttpClientRequest.put("/api/media/external").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(SwitchExternalMedia200),
      orElse: unexpectedStatus
    }))
    ),
    "settleExternalMedia": (card, options: Parameters<TaverneApi["settleExternalMedia"]>[1]) => __makePathRequest(HttpClientRequest.put, [card], () => "/api/media/external/" + __encodePathParam("card", card, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(SettleExternalMedia200),
      "400": decodeError("SettleExternalMedia400", SettleExternalMedia400),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "showMessageLook": (options: Parameters<TaverneApi["showMessageLook"]>[0]) => HttpClientRequest.get("/api/media/look").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ShowMessageLook200),
      orElse: unexpectedStatus
    }))
    ),
    "changeMessageLook": (options: Parameters<TaverneApi["changeMessageLook"]>[0]) => HttpClientRequest.put("/api/media/look").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ChangeMessageLook200),
      "400": decodeError("ChangeMessageLook400", ChangeMessageLook400),
      orElse: unexpectedStatus
    }))
    ),
    "listModels": (options: Parameters<TaverneApi["listModels"]>[0]) => HttpClientRequest.get("/api/models").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListModels200),
      "400": decodeError("ListModels400", ListModels400),
      "502": decodeError("ListModels502", ListModels502),
      orElse: unexpectedStatus
    }))
    ),
    "listPersonas": (options: Parameters<TaverneApi["listPersonas"]>[0]) => HttpClientRequest.get("/api/personas").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListPersonas200),
      orElse: unexpectedStatus
    }))
    ),
    "pickDefaultPersona": (options: Parameters<TaverneApi["pickDefaultPersona"]>[0]) => HttpClientRequest.put("/api/personas/default").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("PickDefaultPersona404", PickDefaultPersona404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ),
    "listPersonaPictures": (options: Parameters<TaverneApi["listPersonaPictures"]>[0]) => HttpClientRequest.get("/api/personas/pictures").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListPersonaPictures200),
      orElse: unexpectedStatus
    }))
    ),
    "writePersona": (avatar, options: Parameters<TaverneApi["writePersona"]>[1]) => __makePathRequest(HttpClientRequest.put, [avatar], () => "/api/personas/" + __encodePathParam("avatar", avatar, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(WritePersona200),
      "400": decodeError("WritePersona400", WritePersona400),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "deletePersona": (avatar, options: Parameters<TaverneApi["deletePersona"]>[1]) => __makePathRequest(HttpClientRequest.delete, [avatar], () => "/api/personas/" + __encodePathParam("avatar", avatar, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "404": decodeError("DeletePersona404", DeletePersona404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readPersonaPicture": (avatar, options: Parameters<TaverneApi["readPersonaPicture"]>[1]) => __makePathRequest(HttpClientRequest.get, [avatar], () => "/api/personas/" + __encodePathParam("avatar", avatar, "simple", false) + "/picture").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "v": options?.params?.["v"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "200": decodeBinary,
      "404": decodeError("ReadPersonaPicture404", ReadPersonaPicture404),
      "304": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readPersonaPictureStream": (avatar, options) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [avatar], () => "/api/personas/" + __encodePathParam("avatar", avatar, "simple", false) + "/picture").pipe(
    Effect.map((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "v": options?.params?.["v"] as any }),
      binaryRequest
    ))
  )),
    "replacePersonaPicture": (avatar, options: Parameters<TaverneApi["replacePersonaPicture"]>[1]) => __makePathRequest(HttpClientRequest.put, [avatar], () => "/api/personas/" + __encodePathParam("avatar", avatar, "simple", false) + "/picture").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "x": options?.params?.["x"] as any, "y": options?.params?.["y"] as any, "width": options?.params?.["width"] as any, "height": options?.params?.["height"] as any, "resize": options?.params?.["resize"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "400": decodeError("ReplacePersonaPicture400", ReplacePersonaPicture400),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "deletePersonaPicture": (avatar, options: Parameters<TaverneApi["deletePersonaPicture"]>[1]) => __makePathRequest(HttpClientRequest.delete, [avatar], () => "/api/personas/" + __encodePathParam("avatar", avatar, "simple", false) + "/picture").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "404": decodeError("DeletePersonaPicture404", DeletePersonaPicture404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readPersonaThumbnail": (avatar, options: Parameters<TaverneApi["readPersonaThumbnail"]>[1]) => __makePathRequest(HttpClientRequest.get, [avatar], () => "/api/personas/" + __encodePathParam("avatar", avatar, "simple", false) + "/thumbnail").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "v": options?.params?.["v"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "200": decodeBinary,
      "404": decodeError("ReadPersonaThumbnail404", ReadPersonaThumbnail404),
      "304": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readPersonaThumbnailStream": (avatar, options) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [avatar], () => "/api/personas/" + __encodePathParam("avatar", avatar, "simple", false) + "/thumbnail").pipe(
    Effect.map((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "v": options?.params?.["v"] as any }),
      binaryRequest
    ))
  )),
    "listPresets": (options: Parameters<TaverneApi["listPresets"]>[0]) => HttpClientRequest.get("/api/presets/chat-completion").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListPresets200),
      orElse: unexpectedStatus
    }))
    ),
    "pickActivePreset": (options: Parameters<TaverneApi["pickActivePreset"]>[0]) => HttpClientRequest.put("/api/presets/chat-completion/active").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("PickActivePreset404", PickActivePreset404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ),
    "readPreset": (name, options: Parameters<TaverneApi["readPreset"]>[1]) => __makePathRequest(HttpClientRequest.get, [name], () => "/api/presets/chat-completion/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReadPreset200),
      "404": decodeError("ReadPreset404", ReadPreset404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "savePreset": (name, options: Parameters<TaverneApi["savePreset"]>[1]) => __makePathRequest(HttpClientRequest.put, [name], () => "/api/presets/chat-completion/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "400": decodeError("SavePreset400", SavePreset400),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "deletePreset": (name, options: Parameters<TaverneApi["deletePreset"]>[1]) => __makePathRequest(HttpClientRequest.delete, [name], () => "/api/presets/chat-completion/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "404": decodeError("DeletePreset404", DeletePreset404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "setPromptOrder": (name, options: Parameters<TaverneApi["setPromptOrder"]>[1]) => __makePathRequest(HttpClientRequest.put, [name], () => "/api/presets/chat-completion/" + __encodePathParam("name", name, "simple", false) + "/order").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("SetPromptOrder404", SetPromptOrder404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "createPresetPrompt": (name, options: Parameters<TaverneApi["createPresetPrompt"]>[1]) => __makePathRequest(HttpClientRequest.post, [name], () => "/api/presets/chat-completion/" + __encodePathParam("name", name, "simple", false) + "/prompts").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(CreatePresetPrompt201),
      "400": decodeError("CreatePresetPrompt400", CreatePresetPrompt400),
      "404": decodeError("CreatePresetPrompt404", CreatePresetPrompt404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "changePresetPrompt": (name, identifier, options: Parameters<TaverneApi["changePresetPrompt"]>[2]) => __makePathRequest(HttpClientRequest.put, [name, identifier], () => "/api/presets/chat-completion/" + __encodePathParam("name", name, "simple", false) + "/prompts/" + __encodePathParam("identifier", identifier, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "404": decodeError("ChangePresetPrompt404", ChangePresetPrompt404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "deletePresetPrompt": (name, identifier, options: Parameters<TaverneApi["deletePresetPrompt"]>[2]) => __makePathRequest(HttpClientRequest.delete, [name, identifier], () => "/api/presets/chat-completion/" + __encodePathParam("name", name, "simple", false) + "/prompts/" + __encodePathParam("identifier", identifier, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "400": decodeError("DeletePresetPrompt400", DeletePresetPrompt400),
      "404": decodeError("DeletePresetPrompt404", DeletePresetPrompt404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "listProfiles": (options: Parameters<TaverneApi["listProfiles"]>[0]) => HttpClientRequest.get("/api/profiles").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListProfiles200),
      orElse: unexpectedStatus
    }))
    ),
    "addProfile": (options: Parameters<TaverneApi["addProfile"]>[0]) => HttpClientRequest.post("/api/profiles").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(AddProfile200),
      "400": decodeError("AddProfile400", AddProfile400),
      orElse: unexpectedStatus
    }))
    ),
    "captureProfile": (options: Parameters<TaverneApi["captureProfile"]>[0]) => HttpClientRequest.post("/api/profiles/capture").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(CaptureProfile200),
      "400": decodeError("CaptureProfile400", CaptureProfile400),
      orElse: unexpectedStatus
    }))
    ),
    "replaceProfile": (id, options: Parameters<TaverneApi["replaceProfile"]>[1]) => __makePathRequest(HttpClientRequest.put, [id], () => "/api/profiles/" + __encodePathParam("id", id, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReplaceProfile200),
      "400": decodeError("ReplaceProfile400", ReplaceProfile400),
      "404": decodeError("ReplaceProfile404", ReplaceProfile404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "deleteProfile": (id, options: Parameters<TaverneApi["deleteProfile"]>[1]) => __makePathRequest(HttpClientRequest.delete, [id], () => "/api/profiles/" + __encodePathParam("id", id, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "404": decodeError("DeleteProfile404", DeleteProfile404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "applyProfile": (id, options: Parameters<TaverneApi["applyProfile"]>[1]) => __makePathRequest(HttpClientRequest.post, [id], () => "/api/profiles/" + __encodePathParam("id", id, "simple", false) + "/apply").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ApplyProfile200),
      "404": decodeError("ApplyProfile404", ApplyProfile404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "listQuickReplySets": (options: Parameters<TaverneApi["listQuickReplySets"]>[0]) => HttpClientRequest.get("/api/quick-replies/sets").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListQuickReplySets200),
      orElse: unexpectedStatus
    }))
    ),
    "readQuickReplySet": (name, options: Parameters<TaverneApi["readQuickReplySet"]>[1]) => __makePathRequest(HttpClientRequest.get, [name], () => "/api/quick-replies/sets/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReadQuickReplySet200),
      "404": decodeError("ReadQuickReplySet404", ReadQuickReplySet404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "saveQuickReplySet": (name, options: Parameters<TaverneApi["saveQuickReplySet"]>[1]) => __makePathRequest(HttpClientRequest.put, [name], () => "/api/quick-replies/sets/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "400": decodeError("SaveQuickReplySet400", SaveQuickReplySet400),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "deleteQuickReplySet": (name, options: Parameters<TaverneApi["deleteQuickReplySet"]>[1]) => __makePathRequest(HttpClientRequest.delete, [name], () => "/api/quick-replies/sets/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "404": decodeError("DeleteQuickReplySet404", DeleteQuickReplySet404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "renameQuickReplySet": (name, options: Parameters<TaverneApi["renameQuickReplySet"]>[1]) => __makePathRequest(HttpClientRequest.put, [name], () => "/api/quick-replies/sets/" + __encodePathParam("name", name, "simple", false) + "/name").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "400": decodeError("RenameQuickReplySet400", RenameQuickReplySet400),
      "404": decodeError("RenameQuickReplySet404", RenameQuickReplySet404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readQuickReplySettings": (options: Parameters<TaverneApi["readQuickReplySettings"]>[0]) => HttpClientRequest.get("/api/quick-replies/settings").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReadQuickReplySettings200),
      orElse: unexpectedStatus
    }))
    ),
    "pickQuickReplySets": (options: Parameters<TaverneApi["pickQuickReplySets"]>[0]) => HttpClientRequest.put("/api/quick-replies/settings/sets").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ),
    "setQuickReplySwitches": (options: Parameters<TaverneApi["setQuickReplySwitches"]>[0]) => HttpClientRequest.put("/api/quick-replies/settings/switches").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ),
    "setRegexAllowed": (options: Parameters<TaverneApi["setRegexAllowed"]>[0]) => HttpClientRequest.put("/api/regex/allow").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(SetRegexAllowed200),
      "400": decodeError("SetRegexAllowed400", SetRegexAllowed400),
      orElse: unexpectedStatus
    }))
    ),
    "listDisplayScripts": (options: Parameters<TaverneApi["listDisplayScripts"]>[0]) => HttpClientRequest.get("/api/regex/display").pipe(
      HttpClientRequest.setUrlParams({ "card": options?.params?.["card"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListDisplayScripts200),
      orElse: unexpectedStatus
    }))
    ),
    "readRegexOverview": (options: Parameters<TaverneApi["readRegexOverview"]>[0]) => HttpClientRequest.get("/api/regex/overview").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReadRegexOverview200),
      orElse: unexpectedStatus
    }))
    ),
    "createRegexScript": (options: Parameters<TaverneApi["createRegexScript"]>[0]) => HttpClientRequest.post("/api/regex/scripts").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(CreateRegexScript200),
      "400": decodeError("CreateRegexScript400", CreateRegexScript400),
      orElse: unexpectedStatus
    }))
    ),
    "toggleRegexScript": (id, options: Parameters<TaverneApi["toggleRegexScript"]>[1]) => __makePathRequest(HttpClientRequest.put, [id], () => "/api/regex/scripts/" + __encodePathParam("id", id, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ToggleRegexScript200),
      "404": decodeError("ToggleRegexScript404", ToggleRegexScript404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "deleteRegexScript": (id, options: Parameters<TaverneApi["deleteRegexScript"]>[1]) => __makePathRequest(HttpClientRequest.delete, [id], () => "/api/regex/scripts/" + __encodePathParam("id", id, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(DeleteRegexScript200),
      "404": decodeError("DeleteRegexScript404", DeleteRegexScript404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "updateRegexScript": (id, options: Parameters<TaverneApi["updateRegexScript"]>[1]) => __makePathRequest(HttpClientRequest.patch, [id], () => "/api/regex/scripts/" + __encodePathParam("id", id, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(UpdateRegexScript200),
      "400": decodeError("UpdateRegexScript400", UpdateRegexScript400),
      "404": decodeError("UpdateRegexScript404", UpdateRegexScript404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "listScriptCommands": (options: Parameters<TaverneApi["listScriptCommands"]>[0]) => HttpClientRequest.get("/api/script/commands").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListScriptCommands200),
      orElse: unexpectedStatus
    }))
    ),
    "synthesizeSpeech": (options: Parameters<TaverneApi["synthesizeSpeech"]>[0]) => HttpClientRequest.post("/api/speech").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeBinary,
      "400": decodeError("SynthesizeSpeech400", SynthesizeSpeech400),
      "502": decodeError("SynthesizeSpeech502", SynthesizeSpeech502),
      orElse: unexpectedStatus
    }))
    ),
    "synthesizeSpeechStream": (options) => HttpClientRequest.post("/api/speech").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      binaryRequest
    ),
    "showSpeechSettings": (options: Parameters<TaverneApi["showSpeechSettings"]>[0]) => HttpClientRequest.get("/api/speech/settings").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ShowSpeechSettings200),
      orElse: unexpectedStatus
    }))
    ),
    "changeSpeechSettings": (options: Parameters<TaverneApi["changeSpeechSettings"]>[0]) => HttpClientRequest.put("/api/speech/settings").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ChangeSpeechSettings200),
      "400": decodeError("ChangeSpeechSettings400", ChangeSpeechSettings400),
      orElse: unexpectedStatus
    }))
    ),
    "readStats": (options: Parameters<TaverneApi["readStats"]>[0]) => HttpClientRequest.get("/api/stats").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReadStats200),
      orElse: unexpectedStatus
    }))
    ),
    "recalculateStats": (options: Parameters<TaverneApi["recalculateStats"]>[0]) => HttpClientRequest.post("/api/stats/recalculate").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(RecalculateStats200),
      orElse: unexpectedStatus
    }))
    ),
    "showSummarySettings": (options: Parameters<TaverneApi["showSummarySettings"]>[0]) => HttpClientRequest.get("/api/summary/settings").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ShowSummarySettings200),
      orElse: unexpectedStatus
    }))
    ),
    "changeSummarySettings": (options: Parameters<TaverneApi["changeSummarySettings"]>[0]) => HttpClientRequest.put("/api/summary/settings").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ChangeSummarySettings200),
      "400": decodeError("ChangeSummarySettings400", ChangeSummarySettings400),
      orElse: unexpectedStatus
    }))
    ),
    "listTags": (options: Parameters<TaverneApi["listTags"]>[0]) => HttpClientRequest.get("/api/tags").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListTags200),
      orElse: unexpectedStatus
    }))
    ),
    "createTag": (options: Parameters<TaverneApi["createTag"]>[0]) => HttpClientRequest.post("/api/tags").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "200": decodeSuccess(CreateTag200),
      "201": decodeSuccess(CreateTag201),
      "400": decodeError("CreateTag400", CreateTag400),
      orElse: unexpectedStatus
    }))
    ),
    "deleteTag": (id, options: Parameters<TaverneApi["deleteTag"]>[1]) => __makePathRequest(HttpClientRequest.delete, [id], () => "/api/tags/" + __encodePathParam("id", id, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.setUrlParams({ "merge_into": options?.params?.["merge_into"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "400": decodeError("DeleteTag400", DeleteTag400),
      "404": decodeError("DeleteTag404", DeleteTag404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "changeTag": (id, options: Parameters<TaverneApi["changeTag"]>[1]) => __makePathRequest(HttpClientRequest.patch, [id], () => "/api/tags/" + __encodePathParam("id", id, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ChangeTag200),
      "404": decodeError("ChangeTag404", ChangeTag404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "assignTag": (id, options: Parameters<TaverneApi["assignTag"]>[1]) => __makePathRequest(HttpClientRequest.post, [id], () => "/api/tags/" + __encodePathParam("id", id, "simple", false) + "/assign").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(AssignTag200),
      "404": decodeError("AssignTag404", AssignTag404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "unassignTag": (id, options: Parameters<TaverneApi["unassignTag"]>[1]) => __makePathRequest(HttpClientRequest.post, [id], () => "/api/tags/" + __encodePathParam("id", id, "simple", false) + "/unassign").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(UnassignTag200),
      "404": decodeError("UnassignTag404", UnassignTag404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "translateText": (options: Parameters<TaverneApi["translateText"]>[0]) => HttpClientRequest.post("/api/translate").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(TranslateText200),
      "400": decodeError("TranslateText400", TranslateText400),
      "502": decodeError("TranslateText502", TranslateText502),
      orElse: unexpectedStatus
    }))
    ),
    "showTranslateKeys": (options: Parameters<TaverneApi["showTranslateKeys"]>[0]) => HttpClientRequest.get("/api/translate/keys").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ShowTranslateKeys200),
      orElse: unexpectedStatus
    }))
    ),
    "setTranslateKey": (secret, options: Parameters<TaverneApi["setTranslateKey"]>[1]) => __makePathRequest(HttpClientRequest.put, [secret], () => "/api/translate/keys/" + __encodePathParam("secret", secret, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(SetTranslateKey200),
      "400": decodeError("SetTranslateKey400", SetTranslateKey400),
      "404": decodeError("SetTranslateKey404", SetTranslateKey404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "clearTranslateKey": (secret, options: Parameters<TaverneApi["clearTranslateKey"]>[1]) => __makePathRequest(HttpClientRequest.delete, [secret], () => "/api/translate/keys/" + __encodePathParam("secret", secret, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ClearTranslateKey200),
      "404": decodeError("ClearTranslateKey404", ClearTranslateKey404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "showTranslateSettings": (options: Parameters<TaverneApi["showTranslateSettings"]>[0]) => HttpClientRequest.get("/api/translate/settings").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ShowTranslateSettings200),
      orElse: unexpectedStatus
    }))
    ),
    "changeTranslateSettings": (options: Parameters<TaverneApi["changeTranslateSettings"]>[0]) => HttpClientRequest.put("/api/translate/settings").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ChangeTranslateSettings200),
      "400": decodeError("ChangeTranslateSettings400", ChangeTranslateSettings400),
      orElse: unexpectedStatus
    }))
    ),
    "addFile": (options: Parameters<TaverneApi["addFile"]>[0]) => HttpClientRequest.post("/api/user/files").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(AddFile201),
      "400": decodeError("AddFile400", AddFile400),
      orElse: unexpectedStatus
    }))
    ),
    "readFile": (name, options: Parameters<TaverneApi["readFile"]>[1]) => __makePathRequest(HttpClientRequest.get, [name], () => "/api/user/files/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeBinary,
      "400": decodeError("ReadFile400", ReadFile400),
      "404": decodeError("ReadFile404", ReadFile404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readFileStream": (name) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [name], () => "/api/user/files/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.map((request) => request.pipe(
      binaryRequest
    ))
  )),
    "deleteFile": (name, options: Parameters<TaverneApi["deleteFile"]>[1]) => __makePathRequest(HttpClientRequest.delete, [name], () => "/api/user/files/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "400": decodeError("DeleteFile400", DeleteFile400),
      "404": decodeError("DeleteFile404", DeleteFile404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "addMedia": (folder, options: Parameters<TaverneApi["addMedia"]>[1]) => __makePathRequest(HttpClientRequest.post, [folder], () => "/api/user/images/" + __encodePathParam("folder", folder, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(AddMedia201),
      "400": decodeError("AddMedia400", AddMedia400),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readMedia": (folder, name, options: Parameters<TaverneApi["readMedia"]>[2]) => __makePathRequest(HttpClientRequest.get, [folder, name], () => "/api/user/images/" + __encodePathParam("folder", folder, "simple", false) + "/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeBinary,
      "400": decodeError("ReadMedia400", ReadMedia400),
      "404": decodeError("ReadMedia404", ReadMedia404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readMediaStream": (folder, name) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [folder, name], () => "/api/user/images/" + __encodePathParam("folder", folder, "simple", false) + "/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.map((request) => request.pipe(
      binaryRequest
    ))
  )),
    "deleteMedia": (folder, name, options: Parameters<TaverneApi["deleteMedia"]>[2]) => __makePathRequest(HttpClientRequest.delete, [folder, name], () => "/api/user/images/" + __encodePathParam("folder", folder, "simple", false) + "/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "400": decodeError("DeleteMedia400", DeleteMedia400),
      "404": decodeError("DeleteMedia404", DeleteMedia404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "showVectorSettings": (options: Parameters<TaverneApi["showVectorSettings"]>[0]) => HttpClientRequest.get("/api/vectors/settings").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ShowVectorSettings200),
      orElse: unexpectedStatus
    }))
    ),
    "changeVectorSettings": (options: Parameters<TaverneApi["changeVectorSettings"]>[0]) => HttpClientRequest.put("/api/vectors/settings").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ChangeVectorSettings200),
      "400": decodeError("ChangeVectorSettings400", ChangeVectorSettings400),
      orElse: unexpectedStatus
    }))
    ),
    "exportWorkspace": (options: Parameters<TaverneApi["exportWorkspace"]>[0]) => HttpClientRequest.get("/api/workspace/export").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeBinary,
      "400": decodeError("ExportWorkspace400", ExportWorkspace400),
      "500": decodeError("ExportWorkspace500", ExportWorkspace500),
      orElse: unexpectedStatus
    }))
    ),
    "exportWorkspaceStream": () => HttpClientRequest.get("/api/workspace/export").pipe(
      binaryRequest
    ),
    "importWorkspace": (options: Parameters<TaverneApi["importWorkspace"]>[0]) => HttpClientRequest.post("/api/workspace/import").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ImportWorkspace200),
      "400": decodeError("ImportWorkspace400", ImportWorkspace400),
      orElse: unexpectedStatus
    }))
    ),
    "listWorlds": (options: Parameters<TaverneApi["listWorlds"]>[0]) => HttpClientRequest.get("/api/worlds").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListWorlds200),
      orElse: unexpectedStatus
    }))
    ),
    "pickGlobalWorlds": (options: Parameters<TaverneApi["pickGlobalWorlds"]>[0]) => HttpClientRequest.put("/api/worlds/global").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ),
    "readWorldSettings": (options: Parameters<TaverneApi["readWorldSettings"]>[0]) => HttpClientRequest.get("/api/worlds/settings").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReadWorldSettings200),
      orElse: unexpectedStatus
    }))
    ),
    "saveWorldSettings": (options: Parameters<TaverneApi["saveWorldSettings"]>[0]) => HttpClientRequest.put("/api/worlds/settings").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ),
    "readWorld": (name, options: Parameters<TaverneApi["readWorld"]>[1]) => __makePathRequest(HttpClientRequest.get, [name], () => "/api/worlds/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ReadWorld200),
      "404": decodeError("ReadWorld404", ReadWorld404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "saveWorld": (name, options: Parameters<TaverneApi["saveWorld"]>[1]) => __makePathRequest(HttpClientRequest.put, [name], () => "/api/worlds/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "400": decodeError("SaveWorld400", SaveWorld400),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "deleteWorld": (name, options: Parameters<TaverneApi["deleteWorld"]>[1]) => __makePathRequest(HttpClientRequest.delete, [name], () => "/api/worlds/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "404": decodeError("DeleteWorld404", DeleteWorld404),
      "204": () => Effect.void,
      orElse: unexpectedStatus
    }))
    ))
  ),
    "renameWorld": (name, options: Parameters<TaverneApi["renameWorld"]>[1]) => __makePathRequest(HttpClientRequest.post, [name], () => "/api/worlds/" + __encodePathParam("name", name, "simple", false) + "/rename").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(RenameWorld200),
      "400": decodeError("RenameWorld400", RenameWorld400),
      "404": decodeError("RenameWorld404", RenameWorld404),
      "409": decodeError("RenameWorld409", RenameWorld409),
      orElse: unexpectedStatus
    }))
    ))
  )
  }
}

export interface TaverneApi<E = HttpClientError.HttpClientError, R = never> {
  readonly httpClient: HttpClient.HttpClient.With<E, R>
  /**
* Asks the assistant, which answers with the model and connection a chat
* replies through.
* 
* The stream is `text/event-stream`. `text` events carry the answer as it
* arrives, `tool` events the calls it makes to read the app, and a
* `proposal` event a change it proposes, which nothing writes until the user
* applies it through `POST /api/assistant/apply`. The stream ends with one
* `done` event, or one `error` event. Closing the stream stops the answer.
*/
readonly "askAssistant": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof AskAssistantRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AskAssistant400", AskAssistant400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof AskAssistantRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AskAssistant400", AskAssistant400>, R>;
  }
  /**
* Asks the assistant, which answers with the model and connection a chat
* replies through.
* 
* The stream is `text/event-stream`. `text` events carry the answer as it
* arrives, `tool` events the calls it makes to read the app, and a
* `proposal` event a change it proposes, which nothing writes until the user
* applies it through `POST /api/assistant/apply`. The stream ends with one
* `done` event, or one `error` event. Closing the stream stops the answer.
*/
readonly "askAssistantSse": (options: { readonly payload: typeof AskAssistantRequestJson.Encoded }) => Stream.Stream<{ readonly event: string; readonly id: string | undefined; readonly data: AskAssistant200Sse }, E | HttpClientError.HttpClientError | SchemaError | Sse.Retry | Sse.SseError, R | typeof AskAssistant200Sse.DecodingServices>
  /**
* Writes the fields of a proposal the user chose.
* 
* Each field must still hold the `before` it carries; one that changed since
* refuses the whole change with 409, so a proposal never undoes an edit made
* after it. A proposal of something new, such as a character or a lorebook entry, makes it.
*/
readonly "applyAssistantChange": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ApplyAssistantChangeRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ApplyAssistantChange200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ApplyAssistantChange400", ApplyAssistantChange400> | TaverneApiError<"ApplyAssistantChange404", ApplyAssistantChange404> | TaverneApiError<"ApplyAssistantChange409", ApplyAssistantChange409>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ApplyAssistantChangeRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ApplyAssistantChange200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ApplyAssistantChange400", ApplyAssistantChange400> | TaverneApiError<"ApplyAssistantChange404", ApplyAssistantChange404> | TaverneApiError<"ApplyAssistantChange409", ApplyAssistantChange409>, R>;
  }
  /**
* The conversation as it was saved last.
*/
readonly "readAssistantConversation": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params?: typeof ReadAssistantConversationParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<ReadAssistantConversation200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params?: typeof ReadAssistantConversationParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ReadAssistantConversation200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Saves the conversation, unless another device saved one since the page
* read `base`: then it answers 409, and the page reads the newer one.
*/
readonly "saveAssistantConversation": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params?: typeof SaveAssistantConversationParams.Encoded | undefined; readonly payload: typeof SaveAssistantConversationRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<SaveAssistantConversation200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SaveAssistantConversation409", SaveAssistantConversation409>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params?: typeof SaveAssistantConversationParams.Encoded | undefined; readonly payload: typeof SaveAssistantConversationRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<SaveAssistantConversation200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SaveAssistantConversation409", SaveAssistantConversation409>, R>;
  }
  /**
* The file names of every background, sorted.
*/
readonly "listBackgrounds": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListBackgrounds200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListBackgrounds200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* A background in full size.
*/
readonly "readBackground": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ReadBackgroundPathParams.Encoded)["name"], options: { readonly params?: typeof ReadBackgroundParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array | void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadBackground404", ReadBackground404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ReadBackgroundPathParams.Encoded)["name"], options: { readonly params?: typeof ReadBackgroundParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array | void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadBackground404", ReadBackground404>, R>;
  }
  /**
* A background in full size.
*/
readonly "readBackgroundStream": (name: (typeof ReadBackgroundPathParams.Encoded)["name"], options: { readonly params?: typeof ReadBackgroundParams.Encoded | undefined } | undefined) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
  /**
* Uploads a background, over the one of that name if there is one.
* 
* The bytes are stored as they came, as SillyTavern stores them. The name
* loses the characters no file name may hold, and the answer says what it
* became.
*/
readonly "uploadBackground": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof UploadBackgroundPathParams.Encoded)["name"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<UploadBackground200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"UploadBackground400", UploadBackground400>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof UploadBackgroundPathParams.Encoded)["name"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<UploadBackground200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"UploadBackground400", UploadBackground400>, R>;
  }
  /**
* Deletes a background and its thumbnail.
*/
readonly "deleteBackground": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof DeleteBackgroundPathParams.Encoded)["name"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteBackground404", DeleteBackground404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof DeleteBackgroundPathParams.Encoded)["name"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteBackground404", DeleteBackground404>, R>;
  }
  /**
* Renames a background.
* 
* A chat locked to the old name keeps it, as in SillyTavern.
*/
readonly "renameBackground": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof RenameBackgroundPathParams.Encoded)["name"], options: { readonly payload: typeof RenameBackgroundRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<RenameBackground200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RenameBackground400", RenameBackground400> | TaverneApiError<"RenameBackground404", RenameBackground404> | TaverneApiError<"RenameBackground409", RenameBackground409>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof RenameBackgroundPathParams.Encoded)["name"], options: { readonly payload: typeof RenameBackgroundRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<RenameBackground200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RenameBackground400", RenameBackground400> | TaverneApiError<"RenameBackground404", RenameBackground404> | TaverneApiError<"RenameBackground409", RenameBackground409>, R>;
  }
  /**
* A background as a small thumbnail, as many pixels as 160 by 90 in the
* picture's own proportions.
* 
* The thumbnail is kept where SillyTavern keeps its own, and made again once
* the background changes after it. A GIF, or a picture taverne cannot read,
* comes back whole.
*/
readonly "readBackgroundThumbnail": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ReadBackgroundThumbnailPathParams.Encoded)["name"], options: { readonly params?: typeof ReadBackgroundThumbnailParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array | void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadBackgroundThumbnail404", ReadBackgroundThumbnail404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ReadBackgroundThumbnailPathParams.Encoded)["name"], options: { readonly params?: typeof ReadBackgroundThumbnailParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array | void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadBackgroundThumbnail404", ReadBackgroundThumbnail404>, R>;
  }
  /**
* A background as a small thumbnail, as many pixels as 160 by 90 in the
* picture's own proportions.
* 
* The thumbnail is kept where SillyTavern keeps its own, and made again once
* the background changes after it. A GIF, or a picture taverne cannot read,
* comes back whole.
*/
readonly "readBackgroundThumbnailStream": (name: (typeof ReadBackgroundThumbnailPathParams.Encoded)["name"], options: { readonly params?: typeof ReadBackgroundThumbnailParams.Encoded | undefined } | undefined) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
  /**
* Reads prompt caching settings with defaults filled in.
*/
readonly "showCachingSettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ShowCachingSettings200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ShowCachingSettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Updates prompt caching settings under `extension_settings.taverne.caching`.
*/
readonly "changeCachingSettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeCachingSettingsRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ChangeCachingSettings200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeCachingSettings400", ChangeCachingSettings400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeCachingSettingsRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ChangeCachingSettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeCachingSettings400", ChangeCachingSettings400>, R>;
  }
  /**
* Asks a model what an uploaded picture holds.
* 
* The picture goes to `multimodal_model` on the connected provider as one
* user message of the prompt and the picture itself, which is how SillyTavern's
* `caption-image` endpoint sends it. The answer carries the caption and the
* message the caption makes, so the caller sends that message with the
* picture attached.
*/
readonly "captionPicture": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof CaptionPictureRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<CaptionPicture200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CaptionPicture400", CaptionPicture400> | TaverneApiError<"CaptionPicture502", CaptionPicture502>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof CaptionPictureRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<CaptionPicture200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CaptionPicture400", CaptionPicture400> | TaverneApiError<"CaptionPicture502", CaptionPicture502>, R>;
  }
  /**
* The captioning settings, each at SillyTavern's default where
* `settings.json` holds none.
*/
readonly "showCaptionSettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ShowCaptionSettings200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ShowCaptionSettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Changes the captioning settings named, and leaves the rest.
* 
* They are kept in `settings.json` where SillyTavern keeps them, so both
* read the same.
*/
readonly "changeCaptionSettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeCaptionSettingsRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ChangeCaptionSettings200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeCaptionSettings400", ChangeCaptionSettings400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeCaptionSettingsRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ChangeCaptionSettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeCaptionSettings400", ChangeCaptionSettings400>, R>;
  }
  /**
* The characters, from the index, without opening a PNG.
* 
* The index catches up with every PNG that changed since it last looked
* before it answers, so a card SillyTavern wrote shows up here too.
*/
readonly "listCharacters": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params?: typeof ListCharactersParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<ListCharacters200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListCharacters400", ListCharacters400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params?: typeof ListCharactersParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListCharacters200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListCharacters400", ListCharacters400>, R>;
  }
  /**
* Creates a character, from its fields or from a PNG card.
* 
* A JSON body is a card in any of the V1, V2 or V3 shapes, which goes into a
* default picture. An `image/png` body is a card SillyTavern or another tool
* exported, which is imported with its picture and every key it carries,
* and is not a favourite. Either way the file is named after the card's
* name, with a number behind it when that name is taken, and the card gets
* the `chat` and `create_date` SillyTavern gives a new character.
*/
readonly "createCharacter": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof CreateCharacterRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<CreateCharacter201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CreateCharacter400", CreateCharacter400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof CreateCharacterRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<CreateCharacter201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CreateCharacter400", CreateCharacter400>, R>;
  }
  /**
* Deletes several characters, and their chats when asked to, as
* SillyTavern's bulk delete does, with their tags.
* 
* Every card is looked up before any is deleted, so a stem that names no
* card deletes nothing.
*/
readonly "deleteCharacters": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof DeleteCharactersRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteCharacters404", DeleteCharacters404>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof DeleteCharactersRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteCharacters404", DeleteCharacters404>, R>;
  }
  /**
* Imports a character from a card file of any kind SillyTavern imports.
* 
* The body is a PNG card, a JSON card (V1, V2, V3 or a Pygmalion notepad
* export), a CharX archive or a BYAF archive, told apart by what it holds.
* A CharX archive's sprites, backgrounds and other pictures go where
* SillyTavern files them; a BYAF archive's scenarios become chats, spoken in
* by the persona the settings name, and its other pictures and backgrounds
* are kept. The card's tags join the tag list and are given to it. An
* archive that unpacks outside its folder or past 256 MB is refused.
*/
readonly "importCharacter": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ImportCharacter201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ImportCharacter400", ImportCharacter400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ImportCharacter201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ImportCharacter400", ImportCharacter400>, R>;
  }
  /**
* Imports a character from its page on a card site.
* 
* Only the sites SillyTavern imports from are asked, over HTTPS, and every
* redirect or picture link they answer with must lead to one of them too.
*/
readonly "importCharacterUrl": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ImportCharacterUrlRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ImportCharacterUrl201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ImportCharacterUrl400", ImportCharacterUrl400> | TaverneApiError<"ImportCharacterUrl502", ImportCharacterUrl502>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ImportCharacterUrlRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ImportCharacterUrl201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ImportCharacterUrl400", ImportCharacterUrl400> | TaverneApiError<"ImportCharacterUrl502", ImportCharacterUrl502>, R>;
  }
  /**
* One character's card.
*/
readonly "readCharacter": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadCharacterPathParams.Encoded)["card"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ReadCharacter200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadCharacter404", ReadCharacter404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadCharacterPathParams.Encoded)["card"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ReadCharacter200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadCharacter404", ReadCharacter404>, R>;
  }
  /**
* Deletes a character's PNG, and its chats when asked to.
*/
readonly "deleteCharacter": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof DeleteCharacterPathParams.Encoded)["card"], options: { readonly params?: typeof DeleteCharacterParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteCharacter404", DeleteCharacter404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof DeleteCharacterPathParams.Encoded)["card"], options: { readonly params?: typeof DeleteCharacterParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteCharacter404", DeleteCharacter404>, R>;
  }
  /**
* Changes the fields of a card and keeps its picture and its file name.
* 
* The body holds the V2 fields to change, by their names in `data`, such as
* `description` or `alternate_greetings`. Omitted fields stay unchanged, even
* inside `extensions` and `extensions.depth_prompt`. A known field of the wrong
* type, such as `{"tags":"x"}` or `{"extensions":false}`, rejects the whole
* patch with 400. Changing `name` leaves the file name alone. Use the rename
* route to move the file.
*/
readonly "changeCharacter": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ChangeCharacterPathParams.Encoded)["card"], options: { readonly payload: typeof ChangeCharacterRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ChangeCharacter200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeCharacter400", ChangeCharacter400> | TaverneApiError<"ChangeCharacter404", ChangeCharacter404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ChangeCharacterPathParams.Encoded)["card"], options: { readonly payload: typeof ChangeCharacterRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ChangeCharacter200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeCharacter400", ChangeCharacter400> | TaverneApiError<"ChangeCharacter404", ChangeCharacter404>, R>;
  }
  /**
* Lists every backup kept for a character, newest first.
*/
readonly "listBackups": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ListBackupsPathParams.Encoded)["card"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListBackups200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ListBackupsPathParams.Encoded)["card"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListBackups200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Restores a character backup as a new chat, leaving existing chats as they are.
*/
readonly "restoreBackup": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof RestoreBackupPathParams.Encoded)["card"], backup: (typeof RestoreBackupPathParams.Encoded)["backup"], options: { readonly payload: typeof RestoreBackupRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<RestoreBackup201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RestoreBackup404", RestoreBackup404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof RestoreBackupPathParams.Encoded)["card"], backup: (typeof RestoreBackupPathParams.Encoded)["backup"], options: { readonly payload: typeof RestoreBackupRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<RestoreBackup201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RestoreBackup404", RestoreBackup404>, R>;
  }
  /**
* Every chat of one card, sorted by name.
*/
readonly "listChats": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ListChatsPathParams.Encoded)["card"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListChats200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ListChatsPathParams.Encoded)["card"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListChats200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Starts a chat with a card, on its first message or on one of its
* alternate greetings.
* 
* The chat is written as SillyTavern starts one, with the user's default
* persona's name. The greeting it opens on has its macros resolved, while
* the other greetings among its swipes keep theirs until each is picked.
*/
readonly "createChat": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof CreateChatPathParams.Encoded)["card"], options: { readonly payload: typeof CreateChatRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<CreateChat201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CreateChat400", CreateChat400> | TaverneApiError<"CreateChat404", CreateChat404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof CreateChatPathParams.Encoded)["card"], options: { readonly payload: typeof CreateChatRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<CreateChat201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CreateChat400", CreateChat400> | TaverneApiError<"CreateChat404", CreateChat404>, R>;
  }
  /**
* One page of a chat, the newest messages when no page is named.
* 
* A long chat opens on its last page, and the client asks for the pages
* before it as the user scrolls up. The character's first message shows with
* its macros resolved, as SillyTavern shows it, also where the file still
* holds them.
*/
readonly "readChat": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadChatPathParams.Encoded)["card"], chat: (typeof ReadChatPathParams.Encoded)["chat"], options: { readonly params?: typeof ReadChatParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<ReadChat200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadChat404", ReadChat404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadChatPathParams.Encoded)["card"], chat: (typeof ReadChatPathParams.Encoded)["chat"], options: { readonly params?: typeof ReadChatParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ReadChat200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadChat404", ReadChat404>, R>;
  }
  /**
* Deletes a chat.
*/
readonly "deleteChat": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof DeleteChatPathParams.Encoded)["card"], chat: (typeof DeleteChatPathParams.Encoded)["chat"], options: { readonly params: typeof DeleteChatParams.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteChat404", DeleteChat404> | TaverneApiError<"DeleteChat409", DeleteChat409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof DeleteChatPathParams.Encoded)["card"], chat: (typeof DeleteChatPathParams.Encoded)["chat"], options: { readonly params: typeof DeleteChatParams.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteChat404", DeleteChat404> | TaverneApiError<"DeleteChat409", DeleteChat409>, R>;
  }
  /**
* Locks a background to one chat.
* 
* The chat is shown on that background whatever the background of the other
* chats is. It is written as SillyTavern writes it, a CSS `url()` of the file
* under `backgrounds/`, so SillyTavern shows the same one.
*/
readonly "lockChatBackground": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof LockChatBackgroundPathParams.Encoded)["card"], chat: (typeof LockChatBackgroundPathParams.Encoded)["chat"], options: { readonly payload: typeof LockChatBackgroundRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"LockChatBackground404", LockChatBackground404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof LockChatBackgroundPathParams.Encoded)["card"], chat: (typeof LockChatBackgroundPathParams.Encoded)["chat"], options: { readonly payload: typeof LockChatBackgroundRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"LockChatBackground404", LockChatBackground404>, R>;
  }
  /**
* The files of the Data Bank one chat alone draws on.
*/
readonly "listChatDataBank": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ListChatDataBankPathParams.Encoded)["card"], chat: (typeof ListChatDataBankPathParams.Encoded)["chat"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListChatDataBank200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListChatDataBank404", ListChatDataBank404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ListChatDataBankPathParams.Encoded)["card"], chat: (typeof ListChatDataBankPathParams.Encoded)["chat"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListChatDataBank200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListChatDataBank404", ListChatDataBank404>, R>;
  }
  /**
* Adds a stored file to one chat's files of the Data Bank.
*/
readonly "addChatDataBank": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof AddChatDataBankPathParams.Encoded)["card"], chat: (typeof AddChatDataBankPathParams.Encoded)["chat"], options: { readonly payload: typeof AddChatDataBankRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<AddChatDataBank200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddChatDataBank400", AddChatDataBank400> | TaverneApiError<"AddChatDataBank404", AddChatDataBank404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof AddChatDataBankPathParams.Encoded)["card"], chat: (typeof AddChatDataBankPathParams.Encoded)["chat"], options: { readonly payload: typeof AddChatDataBankRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<AddChatDataBank200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddChatDataBank400", AddChatDataBank400> | TaverneApiError<"AddChatDataBank404", AddChatDataBank404>, R>;
  }
  /**
* Takes a file out of one chat's files of the Data Bank, and deletes it and
* its chunks.
*/
readonly "removeChatDataBank": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof RemoveChatDataBankPathParams.Encoded)["card"], chat: (typeof RemoveChatDataBankPathParams.Encoded)["chat"], options: { readonly params: typeof RemoveChatDataBankParams.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RemoveChatDataBank404", RemoveChatDataBank404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof RemoveChatDataBankPathParams.Encoded)["card"], chat: (typeof RemoveChatDataBankPathParams.Encoded)["chat"], options: { readonly params: typeof RemoveChatDataBankParams.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RemoveChatDataBank404", RemoveChatDataBank404>, R>;
  }
  /**
* A chat as a file to download: plain text, or the `.jsonl` file itself.
*/
readonly "exportChat": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ExportChatPathParams.Encoded)["card"], chat: (typeof ExportChatPathParams.Encoded)["chat"], options: { readonly params?: typeof ExportChatParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ExportChat404", ExportChat404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ExportChatPathParams.Encoded)["card"], chat: (typeof ExportChatPathParams.Encoded)["chat"], options: { readonly params?: typeof ExportChatParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ExportChat404", ExportChat404>, R>;
  }
  /**
* A chat as a file to download: plain text, or the `.jsonl` file itself.
*/
readonly "exportChatStream": (card: (typeof ExportChatPathParams.Encoded)["card"], chat: (typeof ExportChatPathParams.Encoded)["chat"], options: { readonly params?: typeof ExportChatParams.Encoded | undefined } | undefined) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
  /**
* What the chat's last message, or the message `index` names, classifies as.
* 
* The `llm` classifier runs: a quiet generation of the chat, as the reply
* route's `kind: quiet` builds one, asked with
* `extension_settings.expressions.llmPrompt` and the labels the character
* has sprites for, or all 28 default labels and the user's own. The chat
* keeps neither the question nor the answer.
*/
readonly "classifyExpression": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ClassifyExpressionPathParams.Encoded)["card"], chat: (typeof ClassifyExpressionPathParams.Encoded)["chat"], options: { readonly payload: typeof ClassifyExpressionRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ClassifyExpression200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ClassifyExpression400", ClassifyExpression400> | TaverneApiError<"ClassifyExpression404", ClassifyExpression404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ClassifyExpressionPathParams.Encoded)["card"], chat: (typeof ClassifyExpressionPathParams.Encoded)["chat"], options: { readonly payload: typeof ClassifyExpressionRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ClassifyExpression200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ClassifyExpression400", ClassifyExpression400> | TaverneApiError<"ClassifyExpression404", ClassifyExpression404>, R>;
  }
  /**
* Turns a character's chat into a group chat.
* 
* A new group named `Group: <character>` holds that character alone and a
* copy of the chat, as SillyTavern's `convertSoloToGroupChat` makes one. The
* character's own chat stays as it is.
*/
readonly "convertChatToGroup": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ConvertChatToGroupPathParams.Encoded)["card"], chat: (typeof ConvertChatToGroupPathParams.Encoded)["chat"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ConvertChatToGroup201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ConvertChatToGroup404", ConvertChatToGroup404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ConvertChatToGroupPathParams.Encoded)["card"], chat: (typeof ConvertChatToGroupPathParams.Encoded)["chat"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ConvertChatToGroup201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ConvertChatToGroup404", ConvertChatToGroup404>, R>;
  }
  /**
* Draws a picture for the chat and puts it in.
* 
* Except for `free` and `raw_last`, the prompt is written by the model: a
* quiet generation with the mode's template from
* `extension_settings.sd.prompts`, run aside: it leaves the chat's reply
* slot free and keeps nothing, so a reply can run while a picture is drawn.
* The settings' prefix, the character's own prefix and the negative prompt are
* then applied as SillyTavern applies them.
* 
* The picture is saved under `user/images/<card>/` and added to the chat as a
* message from the character, carrying it in `extra.media[0]` with the prompt
* as its `title`, in SillyTavern's own shape. A `background` picture goes into
* the backgrounds folder and the chat is shown on it instead.
* 
* Drawing is slow: the request answers once the picture is in the chat.
*/
readonly "drawImage": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof DrawImagePathParams.Encoded)["card"], chat: (typeof DrawImagePathParams.Encoded)["chat"], options: { readonly payload: typeof DrawImageRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<DrawImage201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DrawImage400", DrawImage400> | TaverneApiError<"DrawImage404", DrawImage404> | TaverneApiError<"DrawImage502", DrawImage502>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof DrawImagePathParams.Encoded)["card"], chat: (typeof DrawImagePathParams.Encoded)["chat"], options: { readonly payload: typeof DrawImageRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<DrawImage201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DrawImage400", DrawImage400> | TaverneApiError<"DrawImage404", DrawImage404> | TaverneApiError<"DrawImage502", DrawImage502>, R>;
  }
  /**
* Adds a message at the end of a chat.
* 
* A message the user sends has its macros resolved, as SillyTavern resolves
* them in what the user sends.
*/
readonly "appendMessage": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof AppendMessagePathParams.Encoded)["card"], chat: (typeof AppendMessagePathParams.Encoded)["chat"], options: { readonly payload: typeof AppendMessageRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<AppendMessage201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AppendMessage400", AppendMessage400> | TaverneApiError<"AppendMessage404", AppendMessage404> | TaverneApiError<"AppendMessage409", AppendMessage409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof AppendMessagePathParams.Encoded)["card"], chat: (typeof AppendMessagePathParams.Encoded)["chat"], options: { readonly payload: typeof AppendMessageRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<AppendMessage201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AppendMessage400", AppendMessage400> | TaverneApiError<"AppendMessage404", AppendMessage404> | TaverneApiError<"AppendMessage409", AppendMessage409>, R>;
  }
  /**
* Replaces a message's text, and the text of the swipe it shows.
* 
* The new text has its macros resolved, as SillyTavern's edit resolves them.
* A translation the message carried in `extra.display_text` goes, because it
* translates text the message no longer holds, and the chat would show it
* instead of the edit; SillyTavern's own `translateMessageEdit` drops it the
* same way.
*/
readonly "editMessage": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof EditMessagePathParams.Encoded)["card"], chat: (typeof EditMessagePathParams.Encoded)["chat"], index: (typeof EditMessagePathParams.Encoded)["index"], options: { readonly payload: typeof EditMessageRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<EditMessage200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"EditMessage404", EditMessage404> | TaverneApiError<"EditMessage409", EditMessage409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof EditMessagePathParams.Encoded)["card"], chat: (typeof EditMessagePathParams.Encoded)["chat"], index: (typeof EditMessagePathParams.Encoded)["index"], options: { readonly payload: typeof EditMessageRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<EditMessage200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"EditMessage404", EditMessage404> | TaverneApiError<"EditMessage409", EditMessage409>, R>;
  }
  /**
* Deletes a message, or rewinds the chat from that index onward when `from=true`.
*/
readonly "deleteMessage": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof DeleteMessagePathParams.Encoded)["card"], chat: (typeof DeleteMessagePathParams.Encoded)["chat"], index: (typeof DeleteMessagePathParams.Encoded)["index"], options: { readonly params: typeof DeleteMessageParams.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<DeleteMessage200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteMessage404", DeleteMessage404> | TaverneApiError<"DeleteMessage409", DeleteMessage409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof DeleteMessagePathParams.Encoded)["card"], chat: (typeof DeleteMessagePathParams.Encoded)["chat"], index: (typeof DeleteMessagePathParams.Encoded)["index"], options: { readonly params: typeof DeleteMessageParams.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<DeleteMessage200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteMessage404", DeleteMessage404> | TaverneApiError<"DeleteMessage409", DeleteMessage409>, R>;
  }
  /**
* Copies a chat up to a message into a new chat, as SillyTavern branches.
* 
* The branch is named `<chat> - Branch #<n>`, and its `chat_metadata`
* names the chat it came from as `main_chat`. The message gets the
* branch's name last in its `extra.branches`.
*/
readonly "branchChat": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof BranchChatPathParams.Encoded)["card"], chat: (typeof BranchChatPathParams.Encoded)["chat"], index: (typeof BranchChatPathParams.Encoded)["index"], options: { readonly payload: typeof BranchChatRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<BranchChat201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"BranchChat400", BranchChat400> | TaverneApiError<"BranchChat404", BranchChat404> | TaverneApiError<"BranchChat409", BranchChat409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof BranchChatPathParams.Encoded)["card"], chat: (typeof BranchChatPathParams.Encoded)["chat"], index: (typeof BranchChatPathParams.Encoded)["index"], options: { readonly payload: typeof BranchChatRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<BranchChat201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"BranchChat400", BranchChat400> | TaverneApiError<"BranchChat404", BranchChat404> | TaverneApiError<"BranchChat409", BranchChat409>, R>;
  }
  /**
* Copies a chat up to a message into a named checkpoint.
* 
* The checkpoint's `chat_metadata` names the chat it came from as
* `main_chat`, and the message names the checkpoint in its
* `extra.bookmark_link`, in place of an older one.
*/
readonly "checkpointChat": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof CheckpointChatPathParams.Encoded)["card"], chat: (typeof CheckpointChatPathParams.Encoded)["chat"], index: (typeof CheckpointChatPathParams.Encoded)["index"], options: { readonly payload: typeof CheckpointChatRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<CheckpointChat201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CheckpointChat400", CheckpointChat400> | TaverneApiError<"CheckpointChat404", CheckpointChat404> | TaverneApiError<"CheckpointChat409", CheckpointChat409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof CheckpointChatPathParams.Encoded)["card"], chat: (typeof CheckpointChatPathParams.Encoded)["chat"], index: (typeof CheckpointChatPathParams.Encoded)["index"], options: { readonly payload: typeof CheckpointChatRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<CheckpointChat201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CheckpointChat400", CheckpointChat400> | TaverneApiError<"CheckpointChat404", CheckpointChat404> | TaverneApiError<"CheckpointChat409", CheckpointChat409>, R>;
  }
  /**
* Keeps a message out of the prompt, or lets it back in.
* 
* The message stays in the chat and on screen, as SillyTavern's hide leaves
* it.
*/
readonly "hideMessage": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof HideMessagePathParams.Encoded)["card"], chat: (typeof HideMessagePathParams.Encoded)["chat"], index: (typeof HideMessagePathParams.Encoded)["index"], options: { readonly payload: typeof HideMessageRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<HideMessage200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"HideMessage404", HideMessage404> | TaverneApiError<"HideMessage409", HideMessage409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof HideMessagePathParams.Encoded)["card"], chat: (typeof HideMessagePathParams.Encoded)["chat"], index: (typeof HideMessagePathParams.Encoded)["index"], options: { readonly payload: typeof HideMessageRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<HideMessage200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"HideMessage404", HideMessage404> | TaverneApiError<"HideMessage409", HideMessage409>, R>;
  }
  /**
* Shows one of a message's swipes.
* 
* A greeting picked on the chat's first message has its macros resolved, as
* SillyTavern resolves them when it shows that message.
*/
readonly "pickSwipe": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof PickSwipePathParams.Encoded)["card"], chat: (typeof PickSwipePathParams.Encoded)["chat"], index: (typeof PickSwipePathParams.Encoded)["index"], options: { readonly payload: typeof PickSwipeRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<PickSwipe200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"PickSwipe400", PickSwipe400> | TaverneApiError<"PickSwipe404", PickSwipe404> | TaverneApiError<"PickSwipe409", PickSwipe409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof PickSwipePathParams.Encoded)["card"], chat: (typeof PickSwipePathParams.Encoded)["chat"], index: (typeof PickSwipePathParams.Encoded)["index"], options: { readonly payload: typeof PickSwipeRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<PickSwipe200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"PickSwipe400", PickSwipe400> | TaverneApiError<"PickSwipe404", PickSwipe404> | TaverneApiError<"PickSwipe409", PickSwipe409>, R>;
  }
  /**
* Adds a swipe to a character's message. The message still shows the swipe
* it showed; picking the new one shows it.
*/
readonly "addSwipe": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof AddSwipePathParams.Encoded)["card"], chat: (typeof AddSwipePathParams.Encoded)["chat"], index: (typeof AddSwipePathParams.Encoded)["index"], options: { readonly payload: typeof AddSwipeRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<AddSwipe201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddSwipe400", AddSwipe400> | TaverneApiError<"AddSwipe404", AddSwipe404> | TaverneApiError<"AddSwipe409", AddSwipe409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof AddSwipePathParams.Encoded)["card"], chat: (typeof AddSwipePathParams.Encoded)["chat"], index: (typeof AddSwipePathParams.Encoded)["index"], options: { readonly payload: typeof AddSwipeRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<AddSwipe201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddSwipe400", AddSwipe400> | TaverneApiError<"AddSwipe404", AddSwipe404> | TaverneApiError<"AddSwipe409", AddSwipe409>, R>;
  }
  /**
* Translates one message of a chat and writes the translation into it.
* 
* The translation goes to `extra.display_text`, and the translation of the
* message's reasoning to `extra.reasoning_display_text`, which is where
* SillyTavern keeps them and reads them from, so a chat translated here
* reads the same in SillyTavern. A message with no reasoning left loses the
* translation of the reasoning it once had, rather than showing one that
* belongs to text that is gone.
*/
readonly "translateMessage": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof TranslateMessagePathParams.Encoded)["card"], chat: (typeof TranslateMessagePathParams.Encoded)["chat"], index: (typeof TranslateMessagePathParams.Encoded)["index"], options: { readonly payload: typeof TranslateMessageRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<TranslateMessage200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"TranslateMessage400", TranslateMessage400> | TaverneApiError<"TranslateMessage404", TranslateMessage404> | TaverneApiError<"TranslateMessage409", TranslateMessage409> | TaverneApiError<"TranslateMessage502", TranslateMessage502>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof TranslateMessagePathParams.Encoded)["card"], chat: (typeof TranslateMessagePathParams.Encoded)["chat"], index: (typeof TranslateMessagePathParams.Encoded)["index"], options: { readonly payload: typeof TranslateMessageRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<TranslateMessage200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"TranslateMessage400", TranslateMessage400> | TaverneApiError<"TranslateMessage404", TranslateMessage404> | TaverneApiError<"TranslateMessage409", TranslateMessage409> | TaverneApiError<"TranslateMessage502", TranslateMessage502>, R>;
  }
  /**
* Takes a message's translation out, so it shows its own text again.
*/
readonly "clearMessageTranslation": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ClearMessageTranslationPathParams.Encoded)["card"], chat: (typeof ClearMessageTranslationPathParams.Encoded)["chat"], index: (typeof ClearMessageTranslationPathParams.Encoded)["index"], options: { readonly params: typeof ClearMessageTranslationParams.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ClearMessageTranslation200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ClearMessageTranslation404", ClearMessageTranslation404> | TaverneApiError<"ClearMessageTranslation409", ClearMessageTranslation409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ClearMessageTranslationPathParams.Encoded)["card"], chat: (typeof ClearMessageTranslationPathParams.Encoded)["chat"], index: (typeof ClearMessageTranslationPathParams.Encoded)["index"], options: { readonly params: typeof ClearMessageTranslationParams.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ClearMessageTranslation200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ClearMessageTranslation404", ClearMessageTranslation404> | TaverneApiError<"ClearMessageTranslation409", ClearMessageTranslation409>, R>;
  }
  /**
* Renames a chat.
*/
readonly "renameChat": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof RenameChatPathParams.Encoded)["card"], chat: (typeof RenameChatPathParams.Encoded)["chat"], options: { readonly payload: typeof RenameChatRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<RenameChat200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RenameChat400", RenameChat400> | TaverneApiError<"RenameChat404", RenameChat404> | TaverneApiError<"RenameChat409", RenameChat409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof RenameChatPathParams.Encoded)["card"], chat: (typeof RenameChatPathParams.Encoded)["chat"], options: { readonly payload: typeof RenameChatRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<RenameChat200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RenameChat400", RenameChat400> | TaverneApiError<"RenameChat404", RenameChat404> | TaverneApiError<"RenameChat409", RenameChat409>, R>;
  }
  /**
* Sets the author's note of one chat.
* 
* The note goes in the prompt every `interval` messages the persona sends,
* where `position` says and, in the chat, at `depth` as `role`. It is written
* under SillyTavern's own five `chat_metadata` keys, so SillyTavern reads the
* same note back.
*/
readonly "setChatNote": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof SetChatNotePathParams.Encoded)["card"], chat: (typeof SetChatNotePathParams.Encoded)["chat"], options: { readonly payload: typeof SetChatNoteRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<SetChatNote200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SetChatNote404", SetChatNote404> | TaverneApiError<"SetChatNote409", SetChatNote409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof SetChatNotePathParams.Encoded)["card"], chat: (typeof SetChatNotePathParams.Encoded)["chat"], options: { readonly payload: typeof SetChatNoteRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<SetChatNote200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SetChatNote404", SetChatNote404> | TaverneApiError<"SetChatNote409", SetChatNote409>, R>;
  }
  /**
* Tells the server that a client opened this chat, and runs what that asks
* for.
* 
* A client calls this each time it opens a chat. It runs the quick replies
* of `executeOnChatChange`, which is what SillyTavern's `CHAT_CHANGED`
* stands for, and before them, on the first chat any client opens, those of
* `executeOnStartup`: a server has no chat of its own to run a startup
* script in, and most of what one does needs a chat.
* 
* A run has no client, so its output is dropped and a command that would
* ask the client for something reads empty rather than waiting. `ran` names
* the quick replies that had a script to run.
*/
readonly "chatOpened": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ChatOpenedPathParams.Encoded)["card"], chat: (typeof ChatOpenedPathParams.Encoded)["chat"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ChatOpened200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChatOpened404", ChatOpened404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ChatOpenedPathParams.Encoded)["card"], chat: (typeof ChatOpenedPathParams.Encoded)["chat"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ChatOpened200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChatOpened404", ChatOpened404>, R>;
  }
  /**
* Locks a persona to one chat.
* 
* The chat is written with that persona whatever the default and the selected
* persona are. An avatar no persona has is written as SillyTavern writes it,
* and the chat falls back to the default persona until a persona has it.
*/
readonly "lockChatPersona": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof LockChatPersonaPathParams.Encoded)["card"], chat: (typeof LockChatPersonaPathParams.Encoded)["chat"], options: { readonly payload: typeof LockChatPersonaRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"LockChatPersona404", LockChatPersona404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof LockChatPersonaPathParams.Encoded)["card"], chat: (typeof LockChatPersonaPathParams.Encoded)["chat"], options: { readonly payload: typeof LockChatPersonaRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"LockChatPersona404", LockChatPersona404>, R>;
  }
  /**
* The sets one chat shows on top of the ones every chat and its character
* show, which live in the chat's own `chat_metadata`.
*/
readonly "readChatQuickReplies": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadChatQuickRepliesPathParams.Encoded)["card"], chat: (typeof ReadChatQuickRepliesPathParams.Encoded)["chat"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ReadChatQuickReplies200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadChatQuickReplies404", ReadChatQuickReplies404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadChatQuickRepliesPathParams.Encoded)["card"], chat: (typeof ReadChatQuickRepliesPathParams.Encoded)["chat"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ReadChatQuickReplies200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadChatQuickReplies404", ReadChatQuickReplies404>, R>;
  }
  /**
* Picks the sets one chat shows on top of the ones every chat and its
* character show.
* 
* The list goes in the chat's `chat_metadata.quickReply`, where SillyTavern
* keeps it, so the same chat shows the same sets there.
*/
readonly "pickChatQuickReplies": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof PickChatQuickRepliesPathParams.Encoded)["card"], chat: (typeof PickChatQuickRepliesPathParams.Encoded)["chat"], options: { readonly payload: typeof PickChatQuickRepliesRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"PickChatQuickReplies404", PickChatQuickReplies404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof PickChatQuickRepliesPathParams.Encoded)["card"], chat: (typeof PickChatQuickRepliesPathParams.Encoded)["chat"], options: { readonly payload: typeof PickChatQuickRepliesRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"PickChatQuickReplies404", PickChatQuickReplies404>, R>;
  }
  /**
* Asks for the character's reply and streams it.
* 
* The stream is `text/event-stream`. A `saved` event (`Saved`) comes first
* when the user's message went into the chat, then `text` and `reasoning`
* events (`Piece`) as the reply arrives, a `tools` event (`Called`) each
* time the model's tool calls have run and gone into the chat, then one
* `done` event (`Done`) once the reply is in the chat. The user's message is saved before the model is
* asked; the reply when it ends, is stopped or fails, so what arrived is kept
* whichever way it ends. A reader that goes away stops nothing: the reply
* runs on, goes into the chat, and the change feed tells every device.
* 
* A model nothing names, and a connection with no key or none taverne can
* reach, end the reply the way the provider's own failures do, in `done`, so
* the user's message is in the chat as SillyTavern leaves it.
*/
readonly "reply": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReplyPathParams.Encoded)["card"], chat: (typeof ReplyPathParams.Encoded)["chat"], options: { readonly payload: typeof ReplyRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"Reply400", Reply400> | TaverneApiError<"Reply404", Reply404> | TaverneApiError<"Reply409", Reply409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReplyPathParams.Encoded)["card"], chat: (typeof ReplyPathParams.Encoded)["chat"], options: { readonly payload: typeof ReplyRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"Reply400", Reply400> | TaverneApiError<"Reply404", Reply404> | TaverneApiError<"Reply409", Reply409>, R>;
  }
  /**
* Asks for the character's reply and streams it.
* 
* The stream is `text/event-stream`. A `saved` event (`Saved`) comes first
* when the user's message went into the chat, then `text` and `reasoning`
* events (`Piece`) as the reply arrives, a `tools` event (`Called`) each
* time the model's tool calls have run and gone into the chat, then one
* `done` event (`Done`) once the reply is in the chat. The user's message is saved before the model is
* asked; the reply when it ends, is stopped or fails, so what arrived is kept
* whichever way it ends. A reader that goes away stops nothing: the reply
* runs on, goes into the chat, and the change feed tells every device.
* 
* A model nothing names, and a connection with no key or none taverne can
* reach, end the reply the way the provider's own failures do, in `done`, so
* the user's message is in the chat as SillyTavern leaves it.
*/
readonly "replySse": (card: (typeof ReplyPathParams.Encoded)["card"], chat: (typeof ReplyPathParams.Encoded)["chat"], options: { readonly payload: typeof ReplyRequestJson.Encoded }) => Stream.Stream<{ readonly event: string; readonly id: string | undefined; readonly data: Reply200Sse }, E | HttpClientError.HttpClientError | SchemaError | Sse.Retry | Sse.SseError, R | typeof Reply200Sse.DecodingServices>
  /**
* Stops the reply under way. What arrived is saved, and the reply's stream
* ends with `done` as it ends any other way.
*/
readonly "stopReply": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof StopReplyPathParams.Encoded)["card"], chat: (typeof StopReplyPathParams.Encoded)["chat"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"StopReply404", StopReply404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof StopReplyPathParams.Encoded)["card"], chat: (typeof StopReplyPathParams.Encoded)["chat"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"StopReply404", StopReply404>, R>;
  }
  /**
* The prompt a reply would be asked with, without asking the model or
* changing the chat: each message with what put it there and what it costs.
*/
readonly "replyPrompt": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReplyPromptPathParams.Encoded)["card"], chat: (typeof ReplyPromptPathParams.Encoded)["chat"], options: { readonly payload: typeof ReplyPromptRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ReplyPrompt200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReplyPrompt400", ReplyPrompt400> | TaverneApiError<"ReplyPrompt404", ReplyPrompt404> | TaverneApiError<"ReplyPrompt409", ReplyPrompt409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReplyPromptPathParams.Encoded)["card"], chat: (typeof ReplyPromptPathParams.Encoded)["chat"], options: { readonly payload: typeof ReplyPromptRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ReplyPrompt200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReplyPrompt400", ReplyPrompt400> | TaverneApiError<"ReplyPrompt404", ReplyPrompt404> | TaverneApiError<"ReplyPrompt409", ReplyPrompt409>, R>;
  }
  /**
* Runs a script in one chat and streams what it does.
* 
* The stream is `text/event-stream`. An `output` event (`Output`) carries
* text a command wrote, an `effect` event (`Effect`) something only the
* client can do, and the stream ends with one `done` event (`Done`) carrying
* the last command's value, or one `error` event (`Failed`) naming the
* command, the line and the column the run stopped at. A `/setvar` is saved
* into the chat's `chat_metadata.variables` and a `/setglobalvar` into
* `settings.json` once the run ends, whichever way it ends. Closing the
* stream ends the run.
*/
readonly "runScript": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof RunScriptPathParams.Encoded)["card"], chat: (typeof RunScriptPathParams.Encoded)["chat"], options: { readonly payload: typeof RunScriptRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RunScript404", RunScript404> | TaverneApiError<"RunScript409", RunScript409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof RunScriptPathParams.Encoded)["card"], chat: (typeof RunScriptPathParams.Encoded)["chat"], options: { readonly payload: typeof RunScriptRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RunScript404", RunScript404> | TaverneApiError<"RunScript409", RunScript409>, R>;
  }
  /**
* Runs a script in one chat and streams what it does.
* 
* The stream is `text/event-stream`. An `output` event (`Output`) carries
* text a command wrote, an `effect` event (`Effect`) something only the
* client can do, and the stream ends with one `done` event (`Done`) carrying
* the last command's value, or one `error` event (`Failed`) naming the
* command, the line and the column the run stopped at. A `/setvar` is saved
* into the chat's `chat_metadata.variables` and a `/setglobalvar` into
* `settings.json` once the run ends, whichever way it ends. Closing the
* stream ends the run.
*/
readonly "runScriptSse": (card: (typeof RunScriptPathParams.Encoded)["card"], chat: (typeof RunScriptPathParams.Encoded)["chat"], options: { readonly payload: typeof RunScriptRequestJson.Encoded }) => Stream.Stream<{ readonly event: string; readonly id: string | undefined; readonly data: RunScript200Sse }, E | HttpClientError.HttpClientError | SchemaError | Sse.Retry | Sse.SseError, R | typeof RunScript200Sse.DecodingServices>
  /**
* Hands the suspended run the value its effect was waiting for.
* 
* A run that sent an `effect` event carrying an `answer` ticket is suspended
* until this route brings the value back, which it then hands the next
* command in the pipe. The client that reads the run's stream is the client
* that answers: the answer reaches the run of the chat in the path, and
* closing that stream ends the run instead.
* 
* An answer to a ticket the run has already moved past, to a run that has
* ended, or to a chat running no script at all, is `not_found` and is
* dropped rather than given to the wrong command.
*/
readonly "answerScriptEffect": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof AnswerScriptEffectPathParams.Encoded)["card"], chat: (typeof AnswerScriptEffectPathParams.Encoded)["chat"], ticket: (typeof AnswerScriptEffectPathParams.Encoded)["ticket"], options: { readonly payload: typeof AnswerScriptEffectRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AnswerScriptEffect404", AnswerScriptEffect404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof AnswerScriptEffectPathParams.Encoded)["card"], chat: (typeof AnswerScriptEffectPathParams.Encoded)["chat"], ticket: (typeof AnswerScriptEffectPathParams.Encoded)["ticket"], options: { readonly payload: typeof AnswerScriptEffectRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AnswerScriptEffect404", AnswerScriptEffect404>, R>;
  }
  /**
* The chat's latest summary, the one its next reply is asked with.
*/
readonly "showSummary": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ShowSummaryPathParams.Encoded)["card"], chat: (typeof ShowSummaryPathParams.Encoded)["chat"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ShowSummary200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ShowSummary404", ShowSummary404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ShowSummaryPathParams.Encoded)["card"], chat: (typeof ShowSummaryPathParams.Encoded)["chat"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ShowSummary200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ShowSummary404", ShowSummary404>, R>;
  }
  /**
* Writes the summary by hand. It goes on the message before the last, as
* typing into SillyTavern's summary box puts it there.
*/
readonly "writeSummary": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof WriteSummaryPathParams.Encoded)["card"], chat: (typeof WriteSummaryPathParams.Encoded)["chat"], options: { readonly payload: typeof WriteSummaryRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<WriteSummary200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"WriteSummary404", WriteSummary404> | TaverneApiError<"WriteSummary409", WriteSummary409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof WriteSummaryPathParams.Encoded)["card"], chat: (typeof WriteSummaryPathParams.Encoded)["chat"], options: { readonly payload: typeof WriteSummaryRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<WriteSummary200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"WriteSummary404", WriteSummary404> | TaverneApiError<"WriteSummary409", WriteSummary409>, R>;
  }
  /**
* Summarises the chat now, whatever came since the last summary and
* whatever the settings' source, and answers once the summary is kept.
*/
readonly "summarize": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof SummarizePathParams.Encoded)["card"], chat: (typeof SummarizePathParams.Encoded)["chat"], options: { readonly params?: typeof SummarizeParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<Summarize200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"Summarize400", Summarize400> | TaverneApiError<"Summarize404", Summarize404> | TaverneApiError<"Summarize409", Summarize409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof SummarizePathParams.Encoded)["card"], chat: (typeof SummarizePathParams.Encoded)["chat"], options: { readonly params?: typeof SummarizeParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Summarize200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"Summarize400", Summarize400> | TaverneApiError<"Summarize404", Summarize404> | TaverneApiError<"Summarize409", Summarize409>, R>;
  }
  /**
* Takes the latest summary back, so the one before it goes in again.
*/
readonly "restoreSummary": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof RestoreSummaryPathParams.Encoded)["card"], chat: (typeof RestoreSummaryPathParams.Encoded)["chat"], options: { readonly params: typeof RestoreSummaryParams.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<RestoreSummary200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RestoreSummary404", RestoreSummary404> | TaverneApiError<"RestoreSummary409", RestoreSummary409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof RestoreSummaryPathParams.Encoded)["card"], chat: (typeof RestoreSummaryPathParams.Encoded)["chat"], options: { readonly params: typeof RestoreSummaryParams.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<RestoreSummary200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RestoreSummary404", RestoreSummary404> | TaverneApiError<"RestoreSummary409", RestoreSummary409>, R>;
  }
  /**
* Links a lorebook to one chat.
* 
* The chat draws on that lorebook on top of the card's and the global ones. A
* name no file has is written as SillyTavern writes it and left out of the
* prompt.
*/
readonly "linkChatWorld": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof LinkChatWorldPathParams.Encoded)["card"], chat: (typeof LinkChatWorldPathParams.Encoded)["chat"], options: { readonly payload: typeof LinkChatWorldRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"LinkChatWorld404", LinkChatWorld404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof LinkChatWorldPathParams.Encoded)["card"], chat: (typeof LinkChatWorldPathParams.Encoded)["chat"], options: { readonly payload: typeof LinkChatWorldRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"LinkChatWorld404", LinkChatWorld404>, R>;
  }
  /**
* The files of the Data Bank every chat with one character draws on.
*/
readonly "listCharacterDataBank": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ListCharacterDataBankPathParams.Encoded)["card"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListCharacterDataBank200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListCharacterDataBank404", ListCharacterDataBank404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ListCharacterDataBankPathParams.Encoded)["card"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListCharacterDataBank200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListCharacterDataBank404", ListCharacterDataBank404>, R>;
  }
  /**
* Adds a stored file to one character's files of the Data Bank.
*/
readonly "addCharacterDataBank": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof AddCharacterDataBankPathParams.Encoded)["card"], options: { readonly payload: typeof AddCharacterDataBankRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<AddCharacterDataBank200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddCharacterDataBank400", AddCharacterDataBank400> | TaverneApiError<"AddCharacterDataBank404", AddCharacterDataBank404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof AddCharacterDataBankPathParams.Encoded)["card"], options: { readonly payload: typeof AddCharacterDataBankRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<AddCharacterDataBank200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddCharacterDataBank400", AddCharacterDataBank400> | TaverneApiError<"AddCharacterDataBank404", AddCharacterDataBank404>, R>;
  }
  /**
* Takes a file out of one character's files of the Data Bank, and deletes
* it and its chunks.
*/
readonly "removeCharacterDataBank": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof RemoveCharacterDataBankPathParams.Encoded)["card"], options: { readonly params: typeof RemoveCharacterDataBankParams.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RemoveCharacterDataBank404", RemoveCharacterDataBank404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof RemoveCharacterDataBankPathParams.Encoded)["card"], options: { readonly params: typeof RemoveCharacterDataBankParams.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RemoveCharacterDataBank404", RemoveCharacterDataBank404>, R>;
  }
  /**
* Copies a character's PNG under a new file name, as SillyTavern does.
* 
* A file name that ends in `_<number>` gets the next number, any other one
* `_1`, counting up past the names taken. The chats stay with the original.
*/
readonly "duplicateCharacter": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof DuplicateCharacterPathParams.Encoded)["card"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<DuplicateCharacter201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DuplicateCharacter404", DuplicateCharacter404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof DuplicateCharacterPathParams.Encoded)["card"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<DuplicateCharacter201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DuplicateCharacter404", DuplicateCharacter404>, R>;
  }
  /**
* A character's card to share, as a PNG or as JSON, without what is the
* user's own.
* 
* The card is no favourite and names no chat, as SillyTavern's export leaves
* it; the picture and every other key are the stored ones. The JSON card is
* indented by four spaces, as SillyTavern writes it.
*/
readonly "exportCharacter": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ExportCharacterPathParams.Encoded)["card"], options: { readonly params?: typeof ExportCharacterParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ExportCharacter400", ExportCharacter400> | TaverneApiError<"ExportCharacter404", ExportCharacter404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ExportCharacterPathParams.Encoded)["card"], options: { readonly params?: typeof ExportCharacterParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ExportCharacter400", ExportCharacter400> | TaverneApiError<"ExportCharacter404", ExportCharacter404>, R>;
  }
  /**
* A character's card to share, as a PNG or as JSON, without what is the
* user's own.
* 
* The card is no favourite and names no chat, as SillyTavern's export leaves
* it; the picture and every other key are the stored ones. The JSON card is
* indented by four spaces, as SillyTavern writes it.
*/
readonly "exportCharacterStream": (card: (typeof ExportCharacterPathParams.Encoded)["card"], options: { readonly params?: typeof ExportCharacterParams.Encoded | undefined } | undefined) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
  /**
* Imports a chat file as new chats of a card.
* 
* An `application/jsonl` body is a SillyTavern chat, or a Chub one; an
* `application/json` body is a chat from text-generation-webui, Agnai,
* CAI Tools, KoboldAI Lite or RisuAI. Each chat is named
* `<card's name> - <date> imported`, and a message the file names no
* speaker for goes under the character's nickname, else the card's name, or
* under the user's name.
*/
readonly "importChat": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ImportChatPathParams.Encoded)["card"], options: { readonly payload: typeof ImportChatRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ImportChat201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ImportChat400", ImportChat400> | TaverneApiError<"ImportChat404", ImportChat404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ImportChatPathParams.Encoded)["card"], options: { readonly payload: typeof ImportChatRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ImportChat201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ImportChat400", ImportChat400> | TaverneApiError<"ImportChat404", ImportChat404>, R>;
  }
  /**
* A character's picture in full size, the PNG with its card in it.
*/
readonly "readPicture": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadPicturePathParams.Encoded)["card"], options: { readonly params?: typeof ReadPictureParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array | void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadPicture404", ReadPicture404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadPicturePathParams.Encoded)["card"], options: { readonly params?: typeof ReadPictureParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array | void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadPicture404", ReadPicture404>, R>;
  }
  /**
* A character's picture in full size, the PNG with its card in it.
*/
readonly "readPictureStream": (card: (typeof ReadPicturePathParams.Encoded)["card"], options: { readonly params?: typeof ReadPictureParams.Encoded | undefined } | undefined) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
  /**
* Puts a character's card into a new picture, under the same file name.
* 
* Every field of the card stays as it was. The picture may be cropped, and
* resized to 512 by 768, on the way in; a picture that is not a PNG is
* converted to one.
*/
readonly "replacePicture": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReplacePicturePathParams.Encoded)["card"], options: { readonly params?: typeof ReplacePictureParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReplacePicture400", ReplacePicture400> | TaverneApiError<"ReplacePicture404", ReplacePicture404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReplacePicturePathParams.Encoded)["card"], options: { readonly params?: typeof ReplacePictureParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReplacePicture400", ReplacePicture400> | TaverneApiError<"ReplacePicture404", ReplacePicture404>, R>;
  }
  /**
* A character's picture to show large, a 512 by 768 JPEG cropped from it:
* the card's own size, at a small part of the PNG's bytes, and without the
* card. Kept in `thumbnails/portrait-top/characters`, and made again once the
* card changes after it.
*/
readonly "readPortrait": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadPortraitPathParams.Encoded)["card"], options: { readonly params?: typeof ReadPortraitParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array | void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadPortrait404", ReadPortrait404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadPortraitPathParams.Encoded)["card"], options: { readonly params?: typeof ReadPortraitParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array | void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadPortrait404", ReadPortrait404>, R>;
  }
  /**
* A character's picture to show large, a 512 by 768 JPEG cropped from it:
* the card's own size, at a small part of the PNG's bytes, and without the
* card. Kept in `thumbnails/portrait-top/characters`, and made again once the
* card changes after it.
*/
readonly "readPortraitStream": (card: (typeof ReadPortraitPathParams.Encoded)["card"], options: { readonly params?: typeof ReadPortraitParams.Encoded | undefined } | undefined) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
  /**
* The sets one character shows on top of the ones every chat shows.
*/
readonly "readCharacterQuickReplies": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadCharacterQuickRepliesPathParams.Encoded)["card"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ReadCharacterQuickReplies200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadCharacterQuickRepliesPathParams.Encoded)["card"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ReadCharacterQuickReplies200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Picks the sets one character shows on top of the ones every chat shows.
* 
* An empty list takes the character out of the settings, which is what
* SillyTavern's own save does with a character that shows no set of its own.
*/
readonly "pickCharacterQuickReplies": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof PickCharacterQuickRepliesPathParams.Encoded)["card"], options: { readonly payload: typeof PickCharacterQuickRepliesRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof PickCharacterQuickRepliesPathParams.Encoded)["card"], options: { readonly payload: typeof PickCharacterQuickRepliesRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Renames a character, moving its PNG and its chats folder to the new name.
* 
* When a card of that name is there already, the file gets a number behind
* the name, as SillyTavern names it, so the answer carries the new stem.
*/
readonly "renameCharacter": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof RenameCharacterPathParams.Encoded)["card"], options: { readonly payload: typeof RenameCharacterRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<RenameCharacter200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RenameCharacter400", RenameCharacter400> | TaverneApiError<"RenameCharacter404", RenameCharacter404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof RenameCharacterPathParams.Encoded)["card"], options: { readonly payload: typeof RenameCharacterRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<RenameCharacter200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RenameCharacter400", RenameCharacter400> | TaverneApiError<"RenameCharacter404", RenameCharacter404>, R>;
  }
  /**
* Every expression sprite of a character, sorted by file name.
* 
* They are the picture files of the character's own folder,
* `characters/<card>/`, where SillyTavern's `expressions` extension keeps
* them. A character that was given none has none.
*/
readonly "listSprites": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ListSpritesPathParams.Encoded)["card"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListSprites200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListSprites404", ListSprites404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ListSpritesPathParams.Encoded)["card"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListSprites200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListSprites404", ListSprites404>, R>;
  }
  /**
* Keeps every picture of a zip as a sprite, as SillyTavern's sprite pack
* upload does: each is named after the file it came from, a sprite of that
* name is replaced, and anything in the zip that is no picture is skipped.
*/
readonly "uploadSpritePack": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof UploadSpritePackPathParams.Encoded)["card"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<UploadSpritePack200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"UploadSpritePack400", UploadSpritePack400> | TaverneApiError<"UploadSpritePack404", UploadSpritePack404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof UploadSpritePackPathParams.Encoded)["card"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<UploadSpritePack200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"UploadSpritePack400", UploadSpritePack400> | TaverneApiError<"UploadSpritePack404", UploadSpritePack404>, R>;
  }
  /**
* One sprite's picture, as its own media type.
*/
readonly "readSprite": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadSpritePathParams.Encoded)["card"], sprite: (typeof ReadSpritePathParams.Encoded)["sprite"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadSprite404", ReadSprite404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadSpritePathParams.Encoded)["card"], sprite: (typeof ReadSpritePathParams.Encoded)["sprite"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadSprite404", ReadSprite404>, R>;
  }
  /**
* One sprite's picture, as its own media type.
*/
readonly "readSpriteStream": (card: (typeof ReadSpritePathParams.Encoded)["card"], sprite: (typeof ReadSpritePathParams.Encoded)["sprite"]) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
  /**
* Puts a picture in the character's folder as the sprite `sprite`.
* 
* The extension comes from the picture itself, and a sprite of that name
* already there is replaced, whatever its extension was. A picture that is
* no PNG, JPEG, GIF, WebP, AVIF or BMP is turned down, because a browser
* would not show it or could run what it carries.
*/
readonly "uploadSprite": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof UploadSpritePathParams.Encoded)["card"], sprite: (typeof UploadSpritePathParams.Encoded)["sprite"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<UploadSprite200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"UploadSprite400", UploadSprite400> | TaverneApiError<"UploadSprite404", UploadSprite404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof UploadSpritePathParams.Encoded)["card"], sprite: (typeof UploadSpritePathParams.Encoded)["sprite"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<UploadSprite200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"UploadSprite400", UploadSprite400> | TaverneApiError<"UploadSprite404", UploadSprite404>, R>;
  }
  /**
* Removes a sprite from the character's folder, whatever its extension.
*/
readonly "deleteSprite": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof DeleteSpritePathParams.Encoded)["card"], sprite: (typeof DeleteSpritePathParams.Encoded)["sprite"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteSprite404", DeleteSprite404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof DeleteSpritePathParams.Encoded)["card"], sprite: (typeof DeleteSpritePathParams.Encoded)["sprite"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteSprite404", DeleteSprite404>, R>;
  }
  /**
* A character's picture as a small thumbnail, cropped to 96 by 144.
* 
* The thumbnail is kept where SillyTavern keeps its own, and made again once
* the card changes after it. It is a JPEG, or a PNG when SillyTavern made it
* with its `thumbnails.format` set to `png`.
*/
readonly "readThumbnail": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadThumbnailPathParams.Encoded)["card"], options: { readonly params?: typeof ReadThumbnailParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array | void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadThumbnail404", ReadThumbnail404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadThumbnailPathParams.Encoded)["card"], options: { readonly params?: typeof ReadThumbnailParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array | void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadThumbnail404", ReadThumbnail404>, R>;
  }
  /**
* A character's picture as a small thumbnail, cropped to 96 by 144.
* 
* The thumbnail is kept where SillyTavern keeps its own, and made again once
* the card changes after it. It is a JPEG, or a PNG when SillyTavern made it
* with its `thumbnails.format` set to `png`.
*/
readonly "readThumbnailStream": (card: (typeof ReadThumbnailPathParams.Encoded)["card"], options: { readonly params?: typeof ReadThumbnailParams.Encoded | undefined } | undefined) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
  /**
* Links a lorebook to a card, as the card's `extensions.world`.
* 
* Every chat with that character draws on the lorebook. The card keeps every
* other field, and a name no file has is written as SillyTavern writes it and
* left out of the prompt.
*/
readonly "linkCharacterWorld": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof LinkCharacterWorldPathParams.Encoded)["card"], options: { readonly payload: typeof LinkCharacterWorldRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"LinkCharacterWorld404", LinkCharacterWorld404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof LinkCharacterWorldPathParams.Encoded)["card"], options: { readonly payload: typeof LinkCharacterWorldRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"LinkCharacterWorld404", LinkCharacterWorld404>, R>;
  }
  /**
* Saves the lorebook a card embeds as a lorebook and links the card to it.
* 
* The lorebook is named after the embedded book's `name`, else
* `<character>'s Lorebook`. If the name is taken, the first free name among
* `<name> (1)`, `<name> (2)` and so on is used. Existing lorebooks stay intact.
* The embedded book must have an `entries` array or object.
*/
readonly "saveCharacterWorld": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof SaveCharacterWorldPathParams.Encoded)["card"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<SaveCharacterWorld200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SaveCharacterWorld400", SaveCharacterWorld400> | TaverneApiError<"SaveCharacterWorld404", SaveCharacterWorld404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof SaveCharacterWorldPathParams.Encoded)["card"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<SaveCharacterWorld200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SaveCharacterWorld400", SaveCharacterWorld400> | TaverneApiError<"SaveCharacterWorld404", SaveCharacterWorld404>, R>;
  }
  /**
* Reads the additional lorebooks (`charLore`) linked to a character.
*/
readonly "listCharacterWorlds": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ListCharacterWorldsPathParams.Encoded)["card"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListCharacterWorlds200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListCharacterWorlds404", ListCharacterWorlds404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ListCharacterWorldsPathParams.Encoded)["card"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListCharacterWorlds200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListCharacterWorlds404", ListCharacterWorlds404>, R>;
  }
  /**
* Sets the additional lorebooks (`charLore`) linked to a character.
*/
readonly "setCharacterWorlds": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof SetCharacterWorldsPathParams.Encoded)["card"], options: { readonly payload: typeof SetCharacterWorldsRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SetCharacterWorlds404", SetCharacterWorlds404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof SetCharacterWorldsPathParams.Encoded)["card"], options: { readonly payload: typeof SetCharacterWorldsRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SetCharacterWorlds404", SetCharacterWorlds404>, R>;
  }
  /**
* The chats of every card, the one changed last first.
*/
readonly "recentChats": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params?: typeof RecentChatsParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<RecentChats200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params?: typeof RecentChatsParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<RecentChats200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* The messages of every chat that hold every word searched for.
* 
* The chat changed last comes first, and its last message first.
*/
readonly "searchChats": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params: typeof SearchChatsParams.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<SearchChats200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SearchChats400", SearchChats400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params: typeof SearchChatsParams.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<SearchChats200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SearchChats400", SearchChats400>, R>;
  }
  /**
* The provider replies come from.
*/
readonly "readConnection": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ReadConnection200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadConnection400", ReadConnection400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ReadConnection200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadConnection400", ReadConnection400>, R>;
  }
  /**
* Sends replies to another provider, as SillyTavern's API picker does: the
* settings' `chat_completion_source` and the model kept for it.
*/
readonly "chooseConnection": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChooseConnectionRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ChooseConnection200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChooseConnection400", ChooseConnection400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChooseConnectionRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ChooseConnection200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChooseConnection400", ChooseConnection400>, R>;
  }
  /**
* The text completion connection.
*/
readonly "readTextConnection": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ReadTextConnection200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ReadTextConnection200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Sets the text completion connection up, as SillyTavern's API connections
* and Advanced Formatting panels do: `main_api`, the server `type` with its
* address, model and the selected preset's samplers under
* `textgenerationwebui_settings`, and the templates and the system prompt
* under `power_user`.
*/
readonly "chooseTextConnection": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChooseTextConnectionRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ChooseTextConnection200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChooseTextConnection400", ChooseTextConnection400> | TaverneApiError<"ChooseTextConnection404", ChooseTextConnection404>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChooseTextConnectionRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ChooseTextConnection200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChooseTextConnection400", ChooseTextConnection400> | TaverneApiError<"ChooseTextConnection404", ChooseTextConnection404>, R>;
  }
  /**
* Reads one instruct, context or system prompt template as JSON fields.
*/
readonly "readTextTemplate": {
    <Config extends OperationConfig | undefined = undefined>(kind: (typeof ReadTextTemplatePathParams.Encoded)["kind"], name: (typeof ReadTextTemplatePathParams.Encoded)["name"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ReadTextTemplate200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadTextTemplate400", ReadTextTemplate400> | TaverneApiError<"ReadTextTemplate404", ReadTextTemplate404>, R>;
    <Config extends OperationConfig | undefined = undefined>(kind: (typeof ReadTextTemplatePathParams.Encoded)["kind"], name: (typeof ReadTextTemplatePathParams.Encoded)["name"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ReadTextTemplate200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadTextTemplate400", ReadTextTemplate400> | TaverneApiError<"ReadTextTemplate404", ReadTextTemplate404>, R>;
  }
  /**
* The global files of the Data Bank, which every chat draws on.
*/
readonly "listGlobalDataBank": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListGlobalDataBank200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListGlobalDataBank200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Adds a stored file to the global files of the Data Bank.
* 
* Upload the file with `POST /api/user/files` first and send what that
* answers. A file of the same URL is replaced.
*/
readonly "addGlobalDataBank": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof AddGlobalDataBankRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<AddGlobalDataBank200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddGlobalDataBank400", AddGlobalDataBank400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof AddGlobalDataBankRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<AddGlobalDataBank200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddGlobalDataBank400", AddGlobalDataBank400>, R>;
  }
  /**
* Takes a file out of the global files of the Data Bank, and deletes it and
* its chunks, as SillyTavern's `deleteAttachment` does.
*/
readonly "removeGlobalDataBank": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params: typeof RemoveGlobalDataBankParams.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RemoveGlobalDataBank404", RemoveGlobalDataBank404>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params: typeof RemoveGlobalDataBankParams.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RemoveGlobalDataBank404", RemoveGlobalDataBank404>, R>;
  }
  /**
* Switches a file of the Data Bank off, so no chat draws on it, or back on.
*/
readonly "switchDataBank": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof SwitchDataBankRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof SwitchDataBankRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Returns the next ranked batch of character stems for the Discover deck.
*/
readonly "discoverDeck": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof DiscoverDeckRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<DiscoverDeck200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DiscoverDeck400", DiscoverDeck400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof DiscoverDeckRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<DiscoverDeck200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DiscoverDeck400", DiscoverDeck400>, R>;
  }
  /**
* Starts or resumes background embedding generation for all pending cards.
*/
readonly "startDiscoverEmbed": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof StartDiscoverEmbedRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<StartDiscoverEmbed200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"StartDiscoverEmbed400", StartDiscoverEmbed400> | TaverneApiError<"StartDiscoverEmbed409", StartDiscoverEmbed409>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof StartDiscoverEmbedRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<StartDiscoverEmbed200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"StartDiscoverEmbed400", StartDiscoverEmbed400> | TaverneApiError<"StartDiscoverEmbed409", StartDiscoverEmbed409>, R>;
  }
  /**
* Logs one Discover swipe interaction into durable storage.
*/
readonly "recordDiscoverEvent": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof RecordDiscoverEventRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<RecordDiscoverEvent200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RecordDiscoverEvent400", RecordDiscoverEvent400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof RecordDiscoverEventRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<RecordDiscoverEvent200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RecordDiscoverEvent400", RecordDiscoverEvent400>, R>;
  }
  /**
* Retracts a previously recorded Discover swipe event so Undo does not poison
* taste weights or cooldowns.
*/
readonly "undoDiscoverEvent": {
    <Config extends OperationConfig | undefined = undefined>(id: (typeof UndoDiscoverEventPathParams.Encoded)["id"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<UndoDiscoverEvent200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(id: (typeof UndoDiscoverEventPathParams.Encoded)["id"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<UndoDiscoverEvent200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Cancels any active Discover embedding or retagging background job.
*/
readonly "cancelDiscoverJob": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<CancelDiscoverJob200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<CancelDiscoverJob200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Clears all persisted Discover swipe events without touching AI tags or embeddings.
*/
readonly "resetDiscoverEvents": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ResetDiscoverEvents200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ResetDiscoverEvents200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Starts or resumes background GLM-5.2 library retagging.
*/
readonly "startDiscoverRetag": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof StartDiscoverRetagRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<StartDiscoverRetag200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"StartDiscoverRetag400", StartDiscoverRetag400> | TaverneApiError<"StartDiscoverRetag409", StartDiscoverRetag409>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof StartDiscoverRetagRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<StartDiscoverRetag200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"StartDiscoverRetag400", StartDiscoverRetag400> | TaverneApiError<"StartDiscoverRetag409", StartDiscoverRetag409>, R>;
  }
  /**
* Reports recommender coverage, cost estimates, and active background job progress.
*/
readonly "discoverStatus": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<DiscoverStatus200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<DiscoverStatus200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Sends every change to the data folder as it happens, whoever made it:
* another device, another tab, SillyTavern on the same folder, or a hand
* edit; and each reply as it arrives.
* 
* The stream is `text/event-stream`, one unnamed event per `Change`. Every
* change but `replying` and `resync` carries an `id`; a client that
* reconnects names the last one in `Last-Event-ID`, as `EventSource` does,
* and is sent what it missed, or `resync` when that is no longer kept.
*/
readonly "events": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params?: typeof EventsParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params?: typeof EventsParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Sends every change to the data folder as it happens, whoever made it:
* another device, another tab, SillyTavern on the same folder, or a hand
* edit; and each reply as it arrives.
* 
* The stream is `text/event-stream`, one unnamed event per `Change`. Every
* change but `replying` and `resync` carries an `id`; a client that
* reconnects names the last one in `Last-Event-ID`, as `EventSource` does,
* and is sent what it missed, or `resync` when that is no longer kept.
*/
readonly "eventsSse": (options: { readonly params?: typeof EventsParams.Encoded | undefined } | undefined) => Stream.Stream<{ readonly event: string; readonly id: string | undefined; readonly data: Events200Sse }, E | HttpClientError.HttpClientError | SchemaError | Sse.Retry | Sse.SseError, R | typeof Events200Sse.DecodingServices>
  /**
* The expression settings, each at SillyTavern's default where
* `settings.json` holds none.
*/
readonly "showExpressionSettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ShowExpressionSettings200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ShowExpressionSettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Changes the expression settings named, and leaves the rest.
* 
* They are kept in `settings.json` where SillyTavern keeps them, so both
* read the same.
*/
readonly "changeExpressionSettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeExpressionSettingsRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ChangeExpressionSettings200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeExpressionSettings400", ChangeExpressionSettings400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeExpressionSettingsRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ChangeExpressionSettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeExpressionSettings400", ChangeExpressionSettings400>, R>;
  }
  /**
* Every group, sorted by file name, with when it was made and what its chats
* add up to.
*/
readonly "listGroups": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListGroups200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListGroups200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Makes a group.
* 
* Its id is the moment it was made, as SillyTavern names one, and it opens
* on a chat of that name whose file the first save writes.
*/
readonly "createGroup": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof CreateGroupRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<CreateGroup201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CreateGroup400", CreateGroup400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof CreateGroupRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<CreateGroup201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CreateGroup400", CreateGroup400>, R>;
  }
  /**
* One group, as its file holds it.
*/
readonly "getGroup": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof GetGroupPathParams.Encoded)["group"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<GetGroup200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"GetGroup404", GetGroup404>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof GetGroupPathParams.Encoded)["group"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<GetGroup200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"GetGroup404", GetGroup404>, R>;
  }
  /**
* Writes a whole group over the one that is there.
* 
* The body is the object SillyTavern's `/api/groups/edit` takes, and its `id`
* is the one in the path, so a group cannot be written over another's file.
*/
readonly "saveGroup": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof SaveGroupPathParams.Encoded)["group"], options: { readonly payload: typeof SaveGroupRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<SaveGroup200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SaveGroup400", SaveGroup400> | TaverneApiError<"SaveGroup404", SaveGroup404>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof SaveGroupPathParams.Encoded)["group"], options: { readonly payload: typeof SaveGroupRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<SaveGroup200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SaveGroup400", SaveGroup400> | TaverneApiError<"SaveGroup404", SaveGroup404>, R>;
  }
  /**
* Deletes a group, every chat it names, and its tags.
*/
readonly "deleteGroup": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof DeleteGroupPathParams.Encoded)["group"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteGroup404", DeleteGroup404>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof DeleteGroupPathParams.Encoded)["group"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteGroup404", DeleteGroup404>, R>;
  }
  /**
* The group's chats, in the order the group names them.
*/
readonly "listGroupChats": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof ListGroupChatsPathParams.Encoded)["group"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListGroupChats200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListGroupChats404", ListGroupChats404>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof ListGroupChatsPathParams.Encoded)["group"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListGroupChats200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListGroupChats404", ListGroupChats404>, R>;
  }
  /**
* Starts a chat in the group, on one greeting per member.
* 
* The chat is named for the moment it was started, becomes the one the group
* is on, and is written at once, so that it has a revision to change it
* against. Each member's greeting has its macros resolved for that member.
*/
readonly "startGroupChat": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof StartGroupChatPathParams.Encoded)["group"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<StartGroupChat201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"StartGroupChat404", StartGroupChat404>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof StartGroupChatPathParams.Encoded)["group"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<StartGroupChat201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"StartGroupChat404", StartGroupChat404>, R>;
  }
  /**
* One page of a group's chat, the newest messages when no page is named.
* 
* The first message shows with its macros resolved for the member who sent
* it, also where the file still holds them.
*/
readonly "readGroupChat": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof ReadGroupChatPathParams.Encoded)["group"], chat: (typeof ReadGroupChatPathParams.Encoded)["chat"], options: { readonly params?: typeof ReadGroupChatParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<ReadGroupChat200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadGroupChat404", ReadGroupChat404>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof ReadGroupChatPathParams.Encoded)["group"], chat: (typeof ReadGroupChatPathParams.Encoded)["chat"], options: { readonly params?: typeof ReadGroupChatParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ReadGroupChat200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadGroupChat404", ReadGroupChat404>, R>;
  }
  /**
* Deletes a group's chat.
* 
* A group that was on it moves to its last remaining chat, or to a fresh one
* when none is left.
*/
readonly "deleteGroupChat": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof DeleteGroupChatPathParams.Encoded)["group"], chat: (typeof DeleteGroupChatPathParams.Encoded)["chat"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteGroupChat404", DeleteGroupChat404>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof DeleteGroupChatPathParams.Encoded)["group"], chat: (typeof DeleteGroupChatPathParams.Encoded)["chat"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteGroupChat404", DeleteGroupChat404>, R>;
  }
  /**
* Puts the group on one of its chats.
*/
readonly "openGroupChat": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof OpenGroupChatPathParams.Encoded)["group"], chat: (typeof OpenGroupChatPathParams.Encoded)["chat"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"OpenGroupChat404", OpenGroupChat404>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof OpenGroupChatPathParams.Encoded)["group"], chat: (typeof OpenGroupChatPathParams.Encoded)["chat"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"OpenGroupChat404", OpenGroupChat404>, R>;
  }
  /**
* Adds a message at the end of a group's chat. A member's message names the
* member's card file as its `avatar`.
*/
readonly "appendGroupMessage": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof AppendGroupMessagePathParams.Encoded)["group"], chat: (typeof AppendGroupMessagePathParams.Encoded)["chat"], options: { readonly payload: typeof AppendGroupMessageRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<AppendGroupMessage201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AppendGroupMessage400", AppendGroupMessage400> | TaverneApiError<"AppendGroupMessage404", AppendGroupMessage404> | TaverneApiError<"AppendGroupMessage409", AppendGroupMessage409>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof AppendGroupMessagePathParams.Encoded)["group"], chat: (typeof AppendGroupMessagePathParams.Encoded)["chat"], options: { readonly payload: typeof AppendGroupMessageRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<AppendGroupMessage201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AppendGroupMessage400", AppendGroupMessage400> | TaverneApiError<"AppendGroupMessage404", AppendGroupMessage404> | TaverneApiError<"AppendGroupMessage409", AppendGroupMessage409>, R>;
  }
  /**
* Replaces the text of a message in a group's chat, and the text of the
* swipe it shows.
* 
* A translation the message carried in `extra.display_text` goes with the
* text it translated, as it does for a character's chat.
*/
readonly "editGroupMessage": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof EditGroupMessagePathParams.Encoded)["group"], chat: (typeof EditGroupMessagePathParams.Encoded)["chat"], index: (typeof EditGroupMessagePathParams.Encoded)["index"], options: { readonly payload: typeof EditGroupMessageRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<EditGroupMessage200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"EditGroupMessage404", EditGroupMessage404> | TaverneApiError<"EditGroupMessage409", EditGroupMessage409>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof EditGroupMessagePathParams.Encoded)["group"], chat: (typeof EditGroupMessagePathParams.Encoded)["chat"], index: (typeof EditGroupMessagePathParams.Encoded)["index"], options: { readonly payload: typeof EditGroupMessageRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<EditGroupMessage200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"EditGroupMessage404", EditGroupMessage404> | TaverneApiError<"EditGroupMessage409", EditGroupMessage409>, R>;
  }
  /**
* Deletes a message from a group's chat, or rewinds from `index` onward when
* `from=true`.
*/
readonly "deleteGroupMessage": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof DeleteGroupMessagePathParams.Encoded)["group"], chat: (typeof DeleteGroupMessagePathParams.Encoded)["chat"], index: (typeof DeleteGroupMessagePathParams.Encoded)["index"], options: { readonly params: typeof DeleteGroupMessageParams.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<DeleteGroupMessage200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteGroupMessage404", DeleteGroupMessage404> | TaverneApiError<"DeleteGroupMessage409", DeleteGroupMessage409>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof DeleteGroupMessagePathParams.Encoded)["group"], chat: (typeof DeleteGroupMessagePathParams.Encoded)["chat"], index: (typeof DeleteGroupMessagePathParams.Encoded)["index"], options: { readonly params: typeof DeleteGroupMessageParams.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<DeleteGroupMessage200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteGroupMessage404", DeleteGroupMessage404> | TaverneApiError<"DeleteGroupMessage409", DeleteGroupMessage409>, R>;
  }
  /**
* Keeps a message of a group's chat out of the prompt, or lets it back in.
*/
readonly "hideGroupMessage": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof HideGroupMessagePathParams.Encoded)["group"], chat: (typeof HideGroupMessagePathParams.Encoded)["chat"], index: (typeof HideGroupMessagePathParams.Encoded)["index"], options: { readonly payload: typeof HideGroupMessageRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<HideGroupMessage200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"HideGroupMessage404", HideGroupMessage404> | TaverneApiError<"HideGroupMessage409", HideGroupMessage409>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof HideGroupMessagePathParams.Encoded)["group"], chat: (typeof HideGroupMessagePathParams.Encoded)["chat"], index: (typeof HideGroupMessagePathParams.Encoded)["index"], options: { readonly payload: typeof HideGroupMessageRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<HideGroupMessage200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"HideGroupMessage404", HideGroupMessage404> | TaverneApiError<"HideGroupMessage409", HideGroupMessage409>, R>;
  }
  /**
* Shows one of the swipes of a message in a group's chat.
*/
readonly "pickGroupSwipe": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof PickGroupSwipePathParams.Encoded)["group"], chat: (typeof PickGroupSwipePathParams.Encoded)["chat"], index: (typeof PickGroupSwipePathParams.Encoded)["index"], options: { readonly payload: typeof PickGroupSwipeRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<PickGroupSwipe200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"PickGroupSwipe400", PickGroupSwipe400> | TaverneApiError<"PickGroupSwipe404", PickGroupSwipe404> | TaverneApiError<"PickGroupSwipe409", PickGroupSwipe409>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof PickGroupSwipePathParams.Encoded)["group"], chat: (typeof PickGroupSwipePathParams.Encoded)["chat"], index: (typeof PickGroupSwipePathParams.Encoded)["index"], options: { readonly payload: typeof PickGroupSwipeRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<PickGroupSwipe200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"PickGroupSwipe400", PickGroupSwipe400> | TaverneApiError<"PickGroupSwipe404", PickGroupSwipe404> | TaverneApiError<"PickGroupSwipe409", PickGroupSwipe409>, R>;
  }
  /**
* Adds a swipe to a member's message in a group's chat. The message still
* shows the swipe it showed; picking the new one shows it.
*/
readonly "addGroupSwipe": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof AddGroupSwipePathParams.Encoded)["group"], chat: (typeof AddGroupSwipePathParams.Encoded)["chat"], index: (typeof AddGroupSwipePathParams.Encoded)["index"], options: { readonly payload: typeof AddGroupSwipeRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<AddGroupSwipe201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddGroupSwipe400", AddGroupSwipe400> | TaverneApiError<"AddGroupSwipe404", AddGroupSwipe404> | TaverneApiError<"AddGroupSwipe409", AddGroupSwipe409>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof AddGroupSwipePathParams.Encoded)["group"], chat: (typeof AddGroupSwipePathParams.Encoded)["chat"], index: (typeof AddGroupSwipePathParams.Encoded)["index"], options: { readonly payload: typeof AddGroupSwipeRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<AddGroupSwipe201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddGroupSwipe400", AddGroupSwipe400> | TaverneApiError<"AddGroupSwipe404", AddGroupSwipe404> | TaverneApiError<"AddGroupSwipe409", AddGroupSwipe409>, R>;
  }
  /**
* Renames a group's chat.
* 
* The new name goes last in the group's chats, and a group that was on that
* chat follows it.
*/
readonly "renameGroupChat": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof RenameGroupChatPathParams.Encoded)["group"], chat: (typeof RenameGroupChatPathParams.Encoded)["chat"], options: { readonly payload: typeof RenameGroupChatRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<RenameGroupChat200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RenameGroupChat400", RenameGroupChat400> | TaverneApiError<"RenameGroupChat404", RenameGroupChat404>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof RenameGroupChatPathParams.Encoded)["group"], chat: (typeof RenameGroupChatPathParams.Encoded)["chat"], options: { readonly payload: typeof RenameGroupChatRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<RenameGroupChat200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RenameGroupChat400", RenameGroupChat400> | TaverneApiError<"RenameGroupChat404", RenameGroupChat404>, R>;
  }
  /**
* Sets the author's note of one group chat.
* 
* Writes the same five `chat_metadata` keys the character route writes, so
* SillyTavern reads the same note back.
*/
readonly "setGroupChatNote": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof SetGroupChatNotePathParams.Encoded)["group"], chat: (typeof SetGroupChatNotePathParams.Encoded)["chat"], options: { readonly payload: typeof SetGroupChatNoteRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<SetGroupChatNote200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SetGroupChatNote404", SetGroupChatNote404> | TaverneApiError<"SetGroupChatNote409", SetGroupChatNote409>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof SetGroupChatNotePathParams.Encoded)["group"], chat: (typeof SetGroupChatNotePathParams.Encoded)["chat"], options: { readonly payload: typeof SetGroupChatNoteRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<SetGroupChatNote200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SetGroupChatNote404", SetGroupChatNote404> | TaverneApiError<"SetGroupChatNote409", SetGroupChatNote409>, R>;
  }
  /**
* Asks the group's members for their replies and streams them.
* 
* The stream is `text/event-stream`. A `saved` event comes first when the
* user's message went into the chat. Then, for each member the group's
* strategy picks, a `speaker` event (`Speaker`) names the member, and
* `text`, `reasoning` and `done` events follow as for a character's reply.
* A `round` event (`Round`) ends each round. With `auto`, the next round
* starts the group's `auto_mode_delay` seconds later, until the reply is
* stopped or its reader goes away. A stop ends the round, and auto mode,
* where it is; what arrived is saved. A reader that goes away ends no
* round: its members all answer, and only no new round starts.
*/
readonly "groupReply": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof GroupReplyPathParams.Encoded)["group"], chat: (typeof GroupReplyPathParams.Encoded)["chat"], options: { readonly payload: typeof GroupReplyRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"GroupReply400", GroupReply400> | TaverneApiError<"GroupReply404", GroupReply404> | TaverneApiError<"GroupReply409", GroupReply409>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof GroupReplyPathParams.Encoded)["group"], chat: (typeof GroupReplyPathParams.Encoded)["chat"], options: { readonly payload: typeof GroupReplyRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"GroupReply400", GroupReply400> | TaverneApiError<"GroupReply404", GroupReply404> | TaverneApiError<"GroupReply409", GroupReply409>, R>;
  }
  /**
* Asks the group's members for their replies and streams them.
* 
* The stream is `text/event-stream`. A `saved` event comes first when the
* user's message went into the chat. Then, for each member the group's
* strategy picks, a `speaker` event (`Speaker`) names the member, and
* `text`, `reasoning` and `done` events follow as for a character's reply.
* A `round` event (`Round`) ends each round. With `auto`, the next round
* starts the group's `auto_mode_delay` seconds later, until the reply is
* stopped or its reader goes away. A stop ends the round, and auto mode,
* where it is; what arrived is saved. A reader that goes away ends no
* round: its members all answer, and only no new round starts.
*/
readonly "groupReplySse": (group: (typeof GroupReplyPathParams.Encoded)["group"], chat: (typeof GroupReplyPathParams.Encoded)["chat"], options: { readonly payload: typeof GroupReplyRequestJson.Encoded }) => Stream.Stream<{ readonly event: string; readonly id: string | undefined; readonly data: GroupReply200Sse }, E | HttpClientError.HttpClientError | SchemaError | Sse.Retry | Sse.SseError, R | typeof GroupReply200Sse.DecodingServices>
  /**
* Stops the group's reply under way, the rest of its round, and auto mode.
*/
readonly "stopGroupReply": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof StopGroupReplyPathParams.Encoded)["group"], chat: (typeof StopGroupReplyPathParams.Encoded)["chat"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"StopGroupReply404", StopGroupReply404>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof StopGroupReplyPathParams.Encoded)["group"], chat: (typeof StopGroupReplyPathParams.Encoded)["chat"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"StopGroupReply404", StopGroupReply404>, R>;
  }
  /**
* The prompt the first member the group would pick, or the member named,
* would be asked with, without asking the model or changing the chat.
*/
readonly "groupReplyPrompt": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof GroupReplyPromptPathParams.Encoded)["group"], chat: (typeof GroupReplyPromptPathParams.Encoded)["chat"], options: { readonly payload: typeof GroupReplyPromptRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<GroupReplyPrompt200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"GroupReplyPrompt400", GroupReplyPrompt400> | TaverneApiError<"GroupReplyPrompt404", GroupReplyPrompt404> | TaverneApiError<"GroupReplyPrompt409", GroupReplyPrompt409>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof GroupReplyPromptPathParams.Encoded)["group"], chat: (typeof GroupReplyPromptPathParams.Encoded)["chat"], options: { readonly payload: typeof GroupReplyPromptRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<GroupReplyPrompt200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"GroupReplyPrompt400", GroupReplyPrompt400> | TaverneApiError<"GroupReplyPrompt404", GroupReplyPrompt404> | TaverneApiError<"GroupReplyPrompt409", GroupReplyPrompt409>, R>;
  }
  /**
* The group chat's latest summary, the one its next round is asked with.
*/
readonly "showGroupSummary": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof ShowGroupSummaryPathParams.Encoded)["group"], chat: (typeof ShowGroupSummaryPathParams.Encoded)["chat"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ShowGroupSummary200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ShowGroupSummary404", ShowGroupSummary404>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof ShowGroupSummaryPathParams.Encoded)["group"], chat: (typeof ShowGroupSummaryPathParams.Encoded)["chat"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ShowGroupSummary200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ShowGroupSummary404", ShowGroupSummary404>, R>;
  }
  /**
* Writes the summary of a group's chat by hand. It goes on the message
* before the last, as typing into SillyTavern's summary box puts it there.
*/
readonly "writeGroupSummary": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof WriteGroupSummaryPathParams.Encoded)["group"], chat: (typeof WriteGroupSummaryPathParams.Encoded)["chat"], options: { readonly payload: typeof WriteGroupSummaryRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<WriteGroupSummary200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"WriteGroupSummary404", WriteGroupSummary404> | TaverneApiError<"WriteGroupSummary409", WriteGroupSummary409>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof WriteGroupSummaryPathParams.Encoded)["group"], chat: (typeof WriteGroupSummaryPathParams.Encoded)["chat"], options: { readonly payload: typeof WriteGroupSummaryRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<WriteGroupSummary200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"WriteGroupSummary404", WriteGroupSummary404> | TaverneApiError<"WriteGroupSummary409", WriteGroupSummary409>, R>;
  }
  /**
* Summarises the group's chat now, whatever came since the last summary and
* whatever the settings' source, and answers once the summary is kept.
* 
* The prompt is the one member's the group would hand a quiet turn to, so it
* carries that member's card.
*/
readonly "summarizeGroup": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof SummarizeGroupPathParams.Encoded)["group"], chat: (typeof SummarizeGroupPathParams.Encoded)["chat"], options: { readonly params?: typeof SummarizeGroupParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<SummarizeGroup200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SummarizeGroup400", SummarizeGroup400> | TaverneApiError<"SummarizeGroup404", SummarizeGroup404> | TaverneApiError<"SummarizeGroup409", SummarizeGroup409>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof SummarizeGroupPathParams.Encoded)["group"], chat: (typeof SummarizeGroupPathParams.Encoded)["chat"], options: { readonly params?: typeof SummarizeGroupParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<SummarizeGroup200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SummarizeGroup400", SummarizeGroup400> | TaverneApiError<"SummarizeGroup404", SummarizeGroup404> | TaverneApiError<"SummarizeGroup409", SummarizeGroup409>, R>;
  }
  /**
* Takes the latest summary of a group's chat back, so the one before it goes
* in again.
*/
readonly "restoreGroupSummary": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof RestoreGroupSummaryPathParams.Encoded)["group"], chat: (typeof RestoreGroupSummaryPathParams.Encoded)["chat"], options: { readonly params: typeof RestoreGroupSummaryParams.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<RestoreGroupSummary200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RestoreGroupSummary404", RestoreGroupSummary404> | TaverneApiError<"RestoreGroupSummary409", RestoreGroupSummary409>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof RestoreGroupSummaryPathParams.Encoded)["group"], chat: (typeof RestoreGroupSummaryPathParams.Encoded)["chat"], options: { readonly params: typeof RestoreGroupSummaryParams.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<RestoreGroupSummary200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RestoreGroupSummary404", RestoreGroupSummary404> | TaverneApiError<"RestoreGroupSummary409", RestoreGroupSummary409>, R>;
  }
  /**
* Links a lorebook to one group chat.
*/
readonly "linkGroupChatWorld": {
    <Config extends OperationConfig | undefined = undefined>(group: (typeof LinkGroupChatWorldPathParams.Encoded)["group"], chat: (typeof LinkGroupChatWorldPathParams.Encoded)["chat"], options: { readonly payload: typeof LinkGroupChatWorldRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"LinkGroupChatWorld404", LinkGroupChatWorld404>, R>;
    <Config extends OperationConfig | undefined = undefined>(group: (typeof LinkGroupChatWorldPathParams.Encoded)["group"], chat: (typeof LinkGroupChatWorldPathParams.Encoded)["chat"], options: { readonly payload: typeof LinkGroupChatWorldRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"LinkGroupChatWorld404", LinkGroupChatWorld404>, R>;
  }
  /**
* Answers while the server is up.
* 
* A reverse proxy or a container runtime probes this to tell whether taverne
* is answering yet.
*/
readonly "health": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<Health200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Health200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* The OpenRouter models that answer with pictures, by id.
* 
* The list comes from the provider on every request, because it changes
* without taverne being told. A server with no OpenRouter key answers
* [`crate::api::error::Code::BadRequest`] saying where to set one.
*/
readonly "listImageModels": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListImageModels200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListImageModels400", ListImageModels400> | TaverneApiError<"ListImageModels502", ListImageModels502>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListImageModels200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListImageModels400", ListImageModels400> | TaverneApiError<"ListImageModels502", ListImageModels502>, R>;
  }
  /**
* The image generation settings, each at SillyTavern's default where
* `settings.json` holds none.
*/
readonly "showImageSettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ShowImageSettings200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ShowImageSettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Changes the image generation settings named, and leaves the rest.
* 
* They are kept in `settings.json` where SillyTavern keeps them, so both
* read the same. The maps in it (`prompts`, `character_prompts`,
* `character_negative_prompts`) merge entry by entry: an entry left out is
* kept, and one set to `""` is emptied.
*/
readonly "changeImageSettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeImageSettingsRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ChangeImageSettings200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeImageSettings400", ChangeImageSettings400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeImageSettingsRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ChangeImageSettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeImageSettings400", ChangeImageSettings400>, R>;
  }
  /**
* Every provider taverne keeps keys for, with the keys of each, masked.
*/
readonly "listKeys": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListKeys200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListKeys200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Finishes an OpenRouter OAuth PKCE flow by exchanging `code` server-side
* using the stored `code_verifier`, saving the returned key into
* `secrets.json`, and returning only masked key metadata.
*/
readonly "finishOpenRouterOAuth": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof FinishOpenRouterOAuthRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<FinishOpenRouterOAuth200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"FinishOpenRouterOAuth400", FinishOpenRouterOAuth400> | TaverneApiError<"FinishOpenRouterOAuth502", FinishOpenRouterOAuth502>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof FinishOpenRouterOAuthRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<FinishOpenRouterOAuth200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"FinishOpenRouterOAuth400", FinishOpenRouterOAuth400> | TaverneApiError<"FinishOpenRouterOAuth502", FinishOpenRouterOAuth502>, R>;
  }
  /**
* Starts an OpenRouter OAuth PKCE flow and keeps the `code_verifier` on the
* server so the browser never handles it or the resulting API key.
*/
readonly "startOpenRouterOAuth": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof StartOpenRouterOAuthRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<StartOpenRouterOAuth200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"StartOpenRouterOAuth400", StartOpenRouterOAuth400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof StartOpenRouterOAuthRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<StartOpenRouterOAuth200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"StartOpenRouterOAuth400", StartOpenRouterOAuth400>, R>;
  }
  /**
* Whether there is a key for the provider, where it comes from, and the keys
* kept for it.
*/
readonly "showKeys": {
    <Config extends OperationConfig | undefined = undefined>(provider: (typeof ShowKeysPathParams.Encoded)["provider"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ShowKeys200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ShowKeys404", ShowKeys404>, R>;
    <Config extends OperationConfig | undefined = undefined>(provider: (typeof ShowKeysPathParams.Encoded)["provider"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ShowKeys200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ShowKeys404", ShowKeys404>, R>;
  }
  /**
* Adds a key for the provider and makes it the one in use.
* 
* The key goes into SillyTavern's `secrets.json` as the provider's active
* key, beside the ones kept before, so SillyTavern uses it too, and no answer
* carries it back. The provider's environment variable still overrides it.
*/
readonly "addKey": {
    <Config extends OperationConfig | undefined = undefined>(provider: (typeof AddKeyPathParams.Encoded)["provider"], options: { readonly payload: typeof AddKeyRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<AddKey200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddKey400", AddKey400> | TaverneApiError<"AddKey404", AddKey404>, R>;
    <Config extends OperationConfig | undefined = undefined>(provider: (typeof AddKeyPathParams.Encoded)["provider"], options: { readonly payload: typeof AddKeyRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<AddKey200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddKey400", AddKey400> | TaverneApiError<"AddKey404", AddKey404>, R>;
  }
  /**
* Takes the provider's active key out of `secrets.json`.
* 
* As in SillyTavern, the next key it keeps for the provider becomes active,
* so the answer says which key is in use now, if any.
*/
readonly "clearKey": {
    <Config extends OperationConfig | undefined = undefined>(provider: (typeof ClearKeyPathParams.Encoded)["provider"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ClearKey200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ClearKey404", ClearKey404>, R>;
    <Config extends OperationConfig | undefined = undefined>(provider: (typeof ClearKeyPathParams.Encoded)["provider"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ClearKey200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ClearKey404", ClearKey404>, R>;
  }
  /**
* Takes one key kept for the provider out of `secrets.json`. When it was the
* one in use, the first key left takes its place.
*/
readonly "removeKey": {
    <Config extends OperationConfig | undefined = undefined>(provider: (typeof RemoveKeyPathParams.Encoded)["provider"], id: (typeof RemoveKeyPathParams.Encoded)["id"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<RemoveKey200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RemoveKey404", RemoveKey404>, R>;
    <Config extends OperationConfig | undefined = undefined>(provider: (typeof RemoveKeyPathParams.Encoded)["provider"], id: (typeof RemoveKeyPathParams.Encoded)["id"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<RemoveKey200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RemoveKey404", RemoveKey404>, R>;
  }
  /**
* Makes a key kept for the provider the one in use.
*/
readonly "pickKey": {
    <Config extends OperationConfig | undefined = undefined>(provider: (typeof PickKeyPathParams.Encoded)["provider"], id: (typeof PickKeyPathParams.Encoded)["id"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<PickKey200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"PickKey404", PickKey404>, R>;
    <Config extends OperationConfig | undefined = undefined>(provider: (typeof PickKeyPathParams.Encoded)["provider"], id: (typeof PickKeyPathParams.Encoded)["id"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<PickKey200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"PickKey404", PickKey404>, R>;
  }
  /**
* Whether messages may load media from another origin, and which cards settle
* it for themselves.
*/
readonly "showExternalMedia": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ShowExternalMedia200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ShowExternalMedia200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Throws the switch for every card that settles nothing of its own.
* 
* It is `power_user.forbid_external_media` of `settings.json`, so SillyTavern
* reads the same switch.
*/
readonly "switchExternalMedia": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof SwitchExternalMediaRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<SwitchExternalMedia200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof SwitchExternalMediaRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<SwitchExternalMedia200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Settles external media for one card, whichever way the switch is thrown.
* 
* `global` takes the card out of both of SillyTavern's override lists, so the
* switch decides for it again. A card that was renamed or deleted keeps the
* entry it had, as it does in SillyTavern.
*/
readonly "settleExternalMedia": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof SettleExternalMediaPathParams.Encoded)["card"], options: { readonly payload: typeof SettleExternalMediaRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<SettleExternalMedia200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SettleExternalMedia400", SettleExternalMedia400>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof SettleExternalMediaPathParams.Encoded)["card"], options: { readonly payload: typeof SettleExternalMediaRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<SettleExternalMedia200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SettleExternalMedia400", SettleExternalMedia400>, R>;
  }
  /**
* How replies drawn in HTML look and which reply metadata sections appear.
*/
readonly "showMessageLook": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ShowMessageLook200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ShowMessageLook200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Updates how replies drawn in HTML look and which metadata sections appear.
*/
readonly "changeMessageLook": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeMessageLookRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ChangeMessageLook200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeMessageLook400", ChangeMessageLook400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeMessageLookRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ChangeMessageLook200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeMessageLook400", ChangeMessageLook400>, R>;
  }
  /**
* The models the connected provider offers, in the order it lists them.
* 
* The list comes from the provider on every request, because it changes
* without taverne being told. A provider that fails or turns the request down
* answers [`crate::api::error::Code::Upstream`], and a provider with no API
* key yet, one set through `PUT /api/keys/{provider}` or in the server's
* environment, answers [`crate::api::error::Code::BadRequest`] saying where
* to set one: a key nobody has set is the user's to add, not a fault of the
* server's.
*/
readonly "listModels": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListModels200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListModels400", ListModels400> | TaverneApiError<"ListModels502", ListModels502>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListModels200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListModels400", ListModels400> | TaverneApiError<"ListModels502", ListModels502>, R>;
  }
  /**
* Every persona the user writes as.
* 
* The order is the one the settings list them in, which is the order
* SillyTavern shows.
*/
readonly "listPersonas": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListPersonas200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListPersonas200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Picks the persona a new chat is written with.
*/
readonly "pickDefaultPersona": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof PickDefaultPersonaRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"PickDefaultPersona404", PickDefaultPersona404>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof PickDefaultPersonaRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"PickDefaultPersona404", PickDefaultPersona404>, R>;
  }
  /**
* The file names of every picture in the `User Avatars` folder, whether a
* persona has it or not.
*/
readonly "listPersonaPictures": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListPersonaPictures200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListPersonaPictures200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Writes a persona under the picture file name `avatar`.
* 
* One route creates and changes, because `avatar` is the key the client
* picks: writing to a name no persona has adds that persona, and writing to
* one that is there replaces the fields taverne knows and leaves every other
* key SillyTavern holds there. The picture itself is not written.
*/
readonly "writePersona": {
    <Config extends OperationConfig | undefined = undefined>(avatar: (typeof WritePersonaPathParams.Encoded)["avatar"], options: { readonly payload: typeof WritePersonaRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<WritePersona200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"WritePersona400", WritePersona400>, R>;
    <Config extends OperationConfig | undefined = undefined>(avatar: (typeof WritePersonaPathParams.Encoded)["avatar"], options: { readonly payload: typeof WritePersonaRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<WritePersona200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"WritePersona400", WritePersona400>, R>;
  }
  /**
* Takes a persona out of the settings.
* 
* The persona's picture file stays in the `User Avatars` folder, and
* `default_persona` is cleared when it named this persona.
*/
readonly "deletePersona": {
    <Config extends OperationConfig | undefined = undefined>(avatar: (typeof DeletePersonaPathParams.Encoded)["avatar"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeletePersona404", DeletePersona404>, R>;
    <Config extends OperationConfig | undefined = undefined>(avatar: (typeof DeletePersonaPathParams.Encoded)["avatar"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeletePersona404", DeletePersona404>, R>;
  }
  /**
* A persona's picture in full size.
*/
readonly "readPersonaPicture": {
    <Config extends OperationConfig | undefined = undefined>(avatar: (typeof ReadPersonaPicturePathParams.Encoded)["avatar"], options: { readonly params?: typeof ReadPersonaPictureParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array | void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadPersonaPicture404", ReadPersonaPicture404>, R>;
    <Config extends OperationConfig | undefined = undefined>(avatar: (typeof ReadPersonaPicturePathParams.Encoded)["avatar"], options: { readonly params?: typeof ReadPersonaPictureParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array | void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadPersonaPicture404", ReadPersonaPicture404>, R>;
  }
  /**
* A persona's picture in full size.
*/
readonly "readPersonaPictureStream": (avatar: (typeof ReadPersonaPicturePathParams.Encoded)["avatar"], options: { readonly params?: typeof ReadPersonaPictureParams.Encoded | undefined } | undefined) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
  /**
* Writes a persona's picture, over the one of that name if there is one.
* 
* The picture is stored as a PNG, as SillyTavern stores it, whatever format
* it came in, and may be cropped, and resized to 512 by 768, on the way in.
* Its thumbnail is made again on the next request for it. No persona needs to
* have the name yet.
*/
readonly "replacePersonaPicture": {
    <Config extends OperationConfig | undefined = undefined>(avatar: (typeof ReplacePersonaPicturePathParams.Encoded)["avatar"], options: { readonly params?: typeof ReplacePersonaPictureParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReplacePersonaPicture400", ReplacePersonaPicture400>, R>;
    <Config extends OperationConfig | undefined = undefined>(avatar: (typeof ReplacePersonaPicturePathParams.Encoded)["avatar"], options: { readonly params?: typeof ReplacePersonaPictureParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReplacePersonaPicture400", ReplacePersonaPicture400>, R>;
  }
  /**
* Removes a persona's picture and its thumbnail. The persona stays, and shows
* the default picture.
*/
readonly "deletePersonaPicture": {
    <Config extends OperationConfig | undefined = undefined>(avatar: (typeof DeletePersonaPicturePathParams.Encoded)["avatar"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeletePersonaPicture404", DeletePersonaPicture404>, R>;
    <Config extends OperationConfig | undefined = undefined>(avatar: (typeof DeletePersonaPicturePathParams.Encoded)["avatar"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeletePersonaPicture404", DeletePersonaPicture404>, R>;
  }
  /**
* A persona's picture as a small thumbnail, cropped to 96 by 144.
* 
* The thumbnail is kept where SillyTavern keeps its own, and made again once
* the picture changes after it.
*/
readonly "readPersonaThumbnail": {
    <Config extends OperationConfig | undefined = undefined>(avatar: (typeof ReadPersonaThumbnailPathParams.Encoded)["avatar"], options: { readonly params?: typeof ReadPersonaThumbnailParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array | void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadPersonaThumbnail404", ReadPersonaThumbnail404>, R>;
    <Config extends OperationConfig | undefined = undefined>(avatar: (typeof ReadPersonaThumbnailPathParams.Encoded)["avatar"], options: { readonly params?: typeof ReadPersonaThumbnailParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array | void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadPersonaThumbnail404", ReadPersonaThumbnail404>, R>;
  }
  /**
* A persona's picture as a small thumbnail, cropped to 96 by 144.
* 
* The thumbnail is kept where SillyTavern keeps its own, and made again once
* the picture changes after it.
*/
readonly "readPersonaThumbnailStream": (avatar: (typeof ReadPersonaThumbnailPathParams.Encoded)["avatar"], options: { readonly params?: typeof ReadPersonaThumbnailParams.Encoded | undefined } | undefined) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
  /**
* Every chat completion preset of the `OpenAI Settings` folder.
*/
readonly "listPresets": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListPresets200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListPresets200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Selects the chat completion preset the next prompt is built from.
*/
readonly "pickActivePreset": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof PickActivePresetRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"PickActivePreset404", PickActivePreset404>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof PickActivePresetRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"PickActivePreset404", PickActivePreset404>, R>;
  }
  /**
* One chat completion preset, as its file holds it.
* 
* Every key of the file comes back, in the order the file has them, so that
* a client can send it back unchanged.
*/
readonly "readPreset": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ReadPresetPathParams.Encoded)["name"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ReadPreset200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadPreset404", ReadPreset404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ReadPresetPathParams.Encoded)["name"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ReadPreset200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadPreset404", ReadPreset404>, R>;
  }
  /**
* Writes a chat completion preset, over a preset of that name if there is
* one.
* 
* The keys are written in the order they arrive, with the bytes SillyTavern's
* own save writes, so a preset read through this API and sent back lands as
* the same file.
*/
readonly "savePreset": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof SavePresetPathParams.Encoded)["name"], options: { readonly payload: typeof SavePresetRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SavePreset400", SavePreset400>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof SavePresetPathParams.Encoded)["name"], options: { readonly payload: typeof SavePresetRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SavePreset400", SavePreset400>, R>;
  }
  /**
* Deletes a chat completion preset.
*/
readonly "deletePreset": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof DeletePresetPathParams.Encoded)["name"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeletePreset404", DeletePreset404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof DeletePresetPathParams.Encoded)["name"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeletePreset404", DeletePreset404>, R>;
  }
  /**
* Sets the order the prompts of a chat completion preset go into the request
* in, and which of them are on.
* 
* The order is written for the one character id SillyTavern's prompt manager
* reads, and any other id the file holds keeps its own order.
*/
readonly "setPromptOrder": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof SetPromptOrderPathParams.Encoded)["name"], options: { readonly payload: typeof SetPromptOrderRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SetPromptOrder404", SetPromptOrder404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof SetPromptOrderPathParams.Encoded)["name"], options: { readonly payload: typeof SetPromptOrderRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SetPromptOrder404", SetPromptOrder404>, R>;
  }
  /**
* Creates a prompt in a chat completion preset and appends it to the order.
*/
readonly "createPresetPrompt": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof CreatePresetPromptPathParams.Encoded)["name"], options: { readonly payload: typeof CreatePresetPromptRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<CreatePresetPrompt201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CreatePresetPrompt400", CreatePresetPrompt400> | TaverneApiError<"CreatePresetPrompt404", CreatePresetPrompt404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof CreatePresetPromptPathParams.Encoded)["name"], options: { readonly payload: typeof CreatePresetPromptRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<CreatePresetPrompt201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CreatePresetPrompt400", CreatePresetPrompt400> | TaverneApiError<"CreatePresetPrompt404", CreatePresetPrompt404>, R>;
  }
  /**
* Changes one prompt of a chat completion preset.
* 
* The prompt keeps its place among the prompts and its place in the order,
* and a prompt SillyTavern fills in from the chat keeps that too: only the
* keys the body carries change.
*/
readonly "changePresetPrompt": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ChangePresetPromptPathParams.Encoded)["name"], identifier: (typeof ChangePresetPromptPathParams.Encoded)["identifier"], options: { readonly payload: typeof ChangePresetPromptRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangePresetPrompt404", ChangePresetPrompt404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ChangePresetPromptPathParams.Encoded)["name"], identifier: (typeof ChangePresetPromptPathParams.Encoded)["identifier"], options: { readonly payload: typeof ChangePresetPromptRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangePresetPrompt404", ChangePresetPrompt404>, R>;
  }
  /**
* Removes a custom prompt from a chat completion preset and its order.
*/
readonly "deletePresetPrompt": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof DeletePresetPromptPathParams.Encoded)["name"], identifier: (typeof DeletePresetPromptPathParams.Encoded)["identifier"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeletePresetPrompt400", DeletePresetPrompt400> | TaverneApiError<"DeletePresetPrompt404", DeletePresetPrompt404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof DeletePresetPromptPathParams.Encoded)["name"], identifier: (typeof DeletePresetPromptPathParams.Encoded)["identifier"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeletePresetPrompt400", DeletePresetPrompt400> | TaverneApiError<"DeletePresetPrompt404", DeletePresetPrompt404>, R>;
  }
  /**
* The connection profiles, as SillyTavern's connection manager keeps them in
* the settings.
*/
readonly "listProfiles": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListProfiles200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListProfiles200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Adds a profile with the settings the request names. The server gives it
* its id.
*/
readonly "addProfile": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof AddProfileRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<AddProfile200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddProfile400", AddProfile400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof AddProfileRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<AddProfile200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddProfile400", AddProfile400>, R>;
  }
  /**
* Adds a profile of the connection the settings hold now: its provider,
* model, preset, key and, for text completion, templates.
*/
readonly "captureProfile": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof CaptureProfileRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<CaptureProfile200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CaptureProfile400", CaptureProfile400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof CaptureProfileRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<CaptureProfile200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CaptureProfile400", CaptureProfile400>, R>;
  }
  /**
* Replaces the settings of the profile `id`.
*/
readonly "replaceProfile": {
    <Config extends OperationConfig | undefined = undefined>(id: (typeof ReplaceProfilePathParams.Encoded)["id"], options: { readonly payload: typeof ReplaceProfileRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ReplaceProfile200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReplaceProfile400", ReplaceProfile400> | TaverneApiError<"ReplaceProfile404", ReplaceProfile404>, R>;
    <Config extends OperationConfig | undefined = undefined>(id: (typeof ReplaceProfilePathParams.Encoded)["id"], options: { readonly payload: typeof ReplaceProfileRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ReplaceProfile200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReplaceProfile400", ReplaceProfile400> | TaverneApiError<"ReplaceProfile404", ReplaceProfile404>, R>;
  }
  /**
* Takes the profile `id` out.
*/
readonly "deleteProfile": {
    <Config extends OperationConfig | undefined = undefined>(id: (typeof DeleteProfilePathParams.Encoded)["id"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteProfile404", DeleteProfile404>, R>;
    <Config extends OperationConfig | undefined = undefined>(id: (typeof DeleteProfilePathParams.Encoded)["id"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteProfile404", DeleteProfile404>, R>;
  }
  /**
* Switches to the profile `id`: its provider, model, preset, templates and
* key become the ones in use, in the settings and `secrets.json` both, so
* SillyTavern opens on the same connection.
*/
readonly "applyProfile": {
    <Config extends OperationConfig | undefined = undefined>(id: (typeof ApplyProfilePathParams.Encoded)["id"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ApplyProfile200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ApplyProfile404", ApplyProfile404>, R>;
    <Config extends OperationConfig | undefined = undefined>(id: (typeof ApplyProfilePathParams.Encoded)["id"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ApplyProfile200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ApplyProfile404", ApplyProfile404>, R>;
  }
  /**
* Every quick reply set the `QuickReplies` folder holds.
*/
readonly "listQuickReplySets": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListQuickReplySets200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListQuickReplySets200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* One quick reply set, as its file holds it.
* 
* Every key of the file comes back, in the order the file has them, so that a
* client can send it back unchanged. A set SillyTavern wrote before its quick
* reply rewrite comes back migrated, as SillyTavern itself reads it.
*/
readonly "readQuickReplySet": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ReadQuickReplySetPathParams.Encoded)["name"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ReadQuickReplySet200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadQuickReplySet404", ReadQuickReplySet404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ReadQuickReplySetPathParams.Encoded)["name"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ReadQuickReplySet200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadQuickReplySet404", ReadQuickReplySet404>, R>;
  }
  /**
* Writes a quick reply set, over a set of that name if there is one.
* 
* The keys are written in the order they arrive, with the bytes
* SillyTavern's own save writes, so a set read through this API and sent back
* lands as the same file. The `name` key is set to the name in the path,
* since SillyTavern knows a set by that key rather than by its file name.
*/
readonly "saveQuickReplySet": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof SaveQuickReplySetPathParams.Encoded)["name"], options: { readonly payload: typeof SaveQuickReplySetRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SaveQuickReplySet400", SaveQuickReplySet400>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof SaveQuickReplySetPathParams.Encoded)["name"], options: { readonly payload: typeof SaveQuickReplySetRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SaveQuickReplySet400", SaveQuickReplySet400>, R>;
  }
  /**
* Deletes a quick reply set.
*/
readonly "deleteQuickReplySet": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof DeleteQuickReplySetPathParams.Encoded)["name"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteQuickReplySet404", DeleteQuickReplySet404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof DeleteQuickReplySetPathParams.Encoded)["name"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteQuickReplySet404", DeleteQuickReplySet404>, R>;
  }
  /**
* Moves a quick reply set to another name, its file and its `name` key both.
* 
* The set lists that name the old set are left alone, so a set a list names
* goes missing from it until the list is written again, which is what
* SillyTavern's own rename leaves behind.
*/
readonly "renameQuickReplySet": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof RenameQuickReplySetPathParams.Encoded)["name"], options: { readonly payload: typeof RenameQuickReplySetRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RenameQuickReplySet400", RenameQuickReplySet400> | TaverneApiError<"RenameQuickReplySet404", RenameQuickReplySet404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof RenameQuickReplySetPathParams.Encoded)["name"], options: { readonly payload: typeof RenameQuickReplySetRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RenameQuickReplySet400", RenameQuickReplySet400> | TaverneApiError<"RenameQuickReplySet404", RenameQuickReplySet404>, R>;
  }
  /**
* The switches of the quick reply bar, and the sets every chat shows.
*/
readonly "readQuickReplySettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ReadQuickReplySettings200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ReadQuickReplySettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Picks the sets every chat shows, and the order their buttons are drawn in.
* 
* A name no file has is written as SillyTavern writes it, and SillyTavern
* leaves it out of the bar until a set has it.
*/
readonly "pickQuickReplySets": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof PickQuickReplySetsRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof PickQuickReplySetsRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Sets the switches of the quick reply bar.
*/
readonly "setQuickReplySwitches": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof SetQuickReplySwitchesRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof SetQuickReplySwitchesRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Allows or disallows bundled regex scripts for a preset or character card.
*/
readonly "setRegexAllowed": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof SetRegexAllowedRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<SetRegexAllowed200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SetRegexAllowed400", SetRegexAllowed400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof SetRegexAllowedRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<SetRegexAllowed200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SetRegexAllowed400", SetRegexAllowed400>, R>;
  }
  /**
* The regex scripts that change how a chat's messages are shown: the
* settings' own, the selected preset's and the card's, each once the settings
* allow it, less the disabled ones, plus any bundled display scripts waiting
* to be allowed.
*/
readonly "listDisplayScripts": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params?: typeof ListDisplayScriptsParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<ListDisplayScripts200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params?: typeof ListDisplayScriptsParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListDisplayScripts200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Lists global regex scripts and bundled-script permissions for Settings.
*/
readonly "readRegexOverview": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ReadRegexOverview200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ReadRegexOverview200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Creates a new global regex script in `extension_settings.regex`.
*/
readonly "createRegexScript": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof CreateRegexScriptRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<CreateRegexScript200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CreateRegexScript400", CreateRegexScript400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof CreateRegexScriptRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<CreateRegexScript200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CreateRegexScript400", CreateRegexScript400>, R>;
  }
  /**
* Enables or disables one global regex script in `extension_settings.regex`.
*/
readonly "toggleRegexScript": {
    <Config extends OperationConfig | undefined = undefined>(id: (typeof ToggleRegexScriptPathParams.Encoded)["id"], options: { readonly payload: typeof ToggleRegexScriptRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ToggleRegexScript200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ToggleRegexScript404", ToggleRegexScript404>, R>;
    <Config extends OperationConfig | undefined = undefined>(id: (typeof ToggleRegexScriptPathParams.Encoded)["id"], options: { readonly payload: typeof ToggleRegexScriptRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ToggleRegexScript200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ToggleRegexScript404", ToggleRegexScript404>, R>;
  }
  /**
* Deletes a global regex script from `extension_settings.regex`.
*/
readonly "deleteRegexScript": {
    <Config extends OperationConfig | undefined = undefined>(id: (typeof DeleteRegexScriptPathParams.Encoded)["id"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<DeleteRegexScript200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteRegexScript404", DeleteRegexScript404>, R>;
    <Config extends OperationConfig | undefined = undefined>(id: (typeof DeleteRegexScriptPathParams.Encoded)["id"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<DeleteRegexScript200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteRegexScript404", DeleteRegexScript404>, R>;
  }
  /**
* Updates an existing global regex script in `extension_settings.regex`.
*/
readonly "updateRegexScript": {
    <Config extends OperationConfig | undefined = undefined>(id: (typeof UpdateRegexScriptPathParams.Encoded)["id"], options: { readonly payload: typeof UpdateRegexScriptRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<UpdateRegexScript200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"UpdateRegexScript400", UpdateRegexScript400> | TaverneApiError<"UpdateRegexScript404", UpdateRegexScript404>, R>;
    <Config extends OperationConfig | undefined = undefined>(id: (typeof UpdateRegexScriptPathParams.Encoded)["id"], options: { readonly payload: typeof UpdateRegexScriptRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<UpdateRegexScript200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"UpdateRegexScript400", UpdateRegexScript400> | TaverneApiError<"UpdateRegexScript404", UpdateRegexScript404>, R>;
  }
  /**
* Every name a script can call, sorted, each with the arguments its command
* reads.
* 
* This is what a command input completes against, so the server holds the
* one registry rather than the frontend keeping a copy of it: `/sen`
* completes to `/send`, and `/sendas ` offers `name=`. An alias is a name of
* its own here, with `command` naming what it calls. Commands such as
* `/run` that forward arbitrary arguments list only fixed names.
*/
readonly "listScriptCommands": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListScriptCommands200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListScriptCommands200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Synthesizes spoken audio via the configured OpenAI-compatible `/audio/speech` endpoint.
*/
readonly "synthesizeSpeech": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof SynthesizeSpeechRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SynthesizeSpeech400", SynthesizeSpeech400> | TaverneApiError<"SynthesizeSpeech502", SynthesizeSpeech502>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof SynthesizeSpeechRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<Uint8Array, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SynthesizeSpeech400", SynthesizeSpeech400> | TaverneApiError<"SynthesizeSpeech502", SynthesizeSpeech502>, R>;
  }
  /**
* Synthesizes spoken audio via the configured OpenAI-compatible `/audio/speech` endpoint.
*/
readonly "synthesizeSpeechStream": (options: { readonly payload: typeof SynthesizeSpeechRequestJson.Encoded }) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
  /**
* The speech settings, each at SillyTavern's default where `settings.json`
* holds none.
*/
readonly "showSpeechSettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ShowSpeechSettings200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ShowSpeechSettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Changes the speech settings named, and leaves the rest.
* 
* They are kept in `settings.json` where SillyTavern keeps them, so both read
* the same. A change under `System` changes only the keys it names, so the
* voice map survives a change of rate and the other way round, and the
* settings of a provider taverne cannot speak with are never touched.
*/
readonly "changeSpeechSettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeSpeechSettingsRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ChangeSpeechSettings200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeSpeechSettings400", ChangeSpeechSettings400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeSpeechSettingsRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ChangeSpeechSettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeSpeechSettings400", ChangeSpeechSettings400>, R>;
  }
  /**
* The usage stats of every character, as SillyTavern keeps them in
* `stats.json`.
* 
* A data folder without that file gets one worked out from its chats first,
* as SillyTavern does when it starts.
*/
readonly "readStats": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ReadStats200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ReadStats200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Works the usage stats out again from every chat, as SillyTavern's
* "Recalculate" does, and writes them to `stats.json`.
*/
readonly "recalculateStats": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<RecalculateStats200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<RecalculateStats200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* The summary settings, each at SillyTavern's default where `settings.json`
* holds none.
*/
readonly "showSummarySettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ShowSummarySettings200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ShowSummarySettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Changes the summary settings named, and leaves the rest. They are kept in
* `settings.json` where SillyTavern keeps them.
*/
readonly "changeSummarySettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeSummarySettingsRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ChangeSummarySettings200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeSummarySettings400", ChangeSummarySettings400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeSummarySettingsRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ChangeSummarySettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeSummarySettings400", ChangeSummarySettings400>, R>;
  }
  /**
* Every tag, in the order the settings hold them, with who carries each.
*/
readonly "listTags": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListTags200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListTags200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Makes a tag, as a plain tag after every other in the sort order.
* 
* A tag of that name, without regard to case, is answered instead when
* there is one, as SillyTavern does, with `200` rather than `201`.
*/
readonly "createTag": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof CreateTagRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<CreateTag200 | CreateTag201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CreateTag400", CreateTag400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof CreateTagRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<CreateTag200 | CreateTag201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CreateTag400", CreateTag400>, R>;
  }
  /**
* Deletes a tag and takes it off every character and group, putting
* `merge_into` on them instead when it is given.
*/
readonly "deleteTag": {
    <Config extends OperationConfig | undefined = undefined>(id: (typeof DeleteTagPathParams.Encoded)["id"], options: { readonly params?: typeof DeleteTagParams.Encoded | undefined; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteTag400", DeleteTag400> | TaverneApiError<"DeleteTag404", DeleteTag404>, R>;
    <Config extends OperationConfig | undefined = undefined>(id: (typeof DeleteTagPathParams.Encoded)["id"], options: { readonly params?: typeof DeleteTagParams.Encoded | undefined; readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteTag400", DeleteTag400> | TaverneApiError<"DeleteTag404", DeleteTag404>, R>;
  }
  /**
* Renames a tag, makes it a folder or a plain tag again, moves it in the
* sort order or colours it.
*/
readonly "changeTag": {
    <Config extends OperationConfig | undefined = undefined>(id: (typeof ChangeTagPathParams.Encoded)["id"], options: { readonly payload: typeof ChangeTagRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ChangeTag200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeTag404", ChangeTag404>, R>;
    <Config extends OperationConfig | undefined = undefined>(id: (typeof ChangeTagPathParams.Encoded)["id"], options: { readonly payload: typeof ChangeTagRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ChangeTag200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeTag404", ChangeTag404>, R>;
  }
  /**
* Puts a tag on characters and groups, each once.
*/
readonly "assignTag": {
    <Config extends OperationConfig | undefined = undefined>(id: (typeof AssignTagPathParams.Encoded)["id"], options: { readonly payload: typeof AssignTagRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<AssignTag200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AssignTag404", AssignTag404>, R>;
    <Config extends OperationConfig | undefined = undefined>(id: (typeof AssignTagPathParams.Encoded)["id"], options: { readonly payload: typeof AssignTagRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<AssignTag200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AssignTag404", AssignTag404>, R>;
  }
  /**
* Takes a tag off characters and groups.
*/
readonly "unassignTag": {
    <Config extends OperationConfig | undefined = undefined>(id: (typeof UnassignTagPathParams.Encoded)["id"], options: { readonly payload: typeof UnassignTagRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<UnassignTag200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"UnassignTag404", UnassignTag404>, R>;
    <Config extends OperationConfig | undefined = undefined>(id: (typeof UnassignTagPathParams.Encoded)["id"], options: { readonly payload: typeof UnassignTagRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<UnassignTag200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"UnassignTag404", UnassignTag404>, R>;
  }
  /**
* Translates a text with the backend the settings name.
* 
* The answer is the text SillyTavern would write to `extra.display_text`, so
* the same translation can be stored on a message or shown in the composer.
*/
readonly "translateText": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof TranslateTextRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<TranslateText200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"TranslateText400", TranslateText400> | TaverneApiError<"TranslateText502", TranslateText502>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof TranslateTextRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<TranslateText200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"TranslateText400", TranslateText400> | TaverneApiError<"TranslateText502", TranslateText502>, R>;
  }
  /**
* Whether the DeepL and LibreTranslate keys are set, and which
* LibreTranslate server is used.
*/
readonly "showTranslateKeys": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ShowTranslateKeys200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ShowTranslateKeys200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Keeps a translation key, or the LibreTranslate URL, in `secrets.json`.
* 
* It goes in under SillyTavern's own secret name, as the active entry beside
* the ones kept before, so SillyTavern reads it too, and no answer carries it
* back.
*/
readonly "setTranslateKey": {
    <Config extends OperationConfig | undefined = undefined>(secret: (typeof SetTranslateKeyPathParams.Encoded)["secret"], options: { readonly payload: typeof SetTranslateKeyRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<SetTranslateKey200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SetTranslateKey400", SetTranslateKey400> | TaverneApiError<"SetTranslateKey404", SetTranslateKey404>, R>;
    <Config extends OperationConfig | undefined = undefined>(secret: (typeof SetTranslateKeyPathParams.Encoded)["secret"], options: { readonly payload: typeof SetTranslateKeyRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<SetTranslateKey200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SetTranslateKey400", SetTranslateKey400> | TaverneApiError<"SetTranslateKey404", SetTranslateKey404>, R>;
  }
  /**
* Takes a translation key, or the LibreTranslate URL, out of `secrets.json`.
*/
readonly "clearTranslateKey": {
    <Config extends OperationConfig | undefined = undefined>(secret: (typeof ClearTranslateKeyPathParams.Encoded)["secret"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ClearTranslateKey200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ClearTranslateKey404", ClearTranslateKey404>, R>;
    <Config extends OperationConfig | undefined = undefined>(secret: (typeof ClearTranslateKeyPathParams.Encoded)["secret"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ClearTranslateKey200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ClearTranslateKey404", ClearTranslateKey404>, R>;
  }
  /**
* The translation settings, each at SillyTavern's default where
* `settings.json` holds none.
*/
readonly "showTranslateSettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ShowTranslateSettings200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ShowTranslateSettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Changes the translation settings named, and leaves the rest.
* 
* They are kept in `settings.json` where SillyTavern keeps them, under
* `extension_settings.translate`, so both read the same and a key taverne
* does not know stays as it was.
*/
readonly "changeTranslateSettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeTranslateSettingsRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ChangeTranslateSettings200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeTranslateSettings400", ChangeTranslateSettings400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeTranslateSettingsRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ChangeTranslateSettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeTranslateSettings400", ChangeTranslateSettings400>, R>;
  }
  /**
* Keeps a text file, whose text goes into the prompt ahead of the message
* that carries it.
* 
* The body is the file itself, which must be UTF-8 text of at most 4 MiB.
* It is stored under a name of the server's choosing.
*/
readonly "addFile": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<AddFile201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddFile400", AddFile400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<AddFile201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddFile400", AddFile400>, R>;
  }
  /**
* A file, served as plain text.
*/
readonly "readFile": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ReadFilePathParams.Encoded)["name"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadFile400", ReadFile400> | TaverneApiError<"ReadFile404", ReadFile404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ReadFilePathParams.Encoded)["name"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadFile400", ReadFile400> | TaverneApiError<"ReadFile404", ReadFile404>, R>;
  }
  /**
* A file, served as plain text.
*/
readonly "readFileStream": (name: (typeof ReadFilePathParams.Encoded)["name"]) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
  /**
* Deletes a file, and its chunks from the vector storage. A message or the
* Data Bank that names it goes without.
*/
readonly "deleteFile": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof DeleteFilePathParams.Encoded)["name"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteFile400", DeleteFile400> | TaverneApiError<"DeleteFile404", DeleteFile404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof DeleteFilePathParams.Encoded)["name"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteFile400", DeleteFile400> | TaverneApiError<"DeleteFile404", DeleteFile404>, R>;
  }
  /**
* Keeps a picture, video or sound for the messages of a character.
* 
* The body is the file itself. Its kind comes from its bytes: PNG, JPEG,
* GIF, WebP and BMP pictures, MP4 and WebM videos, and WAV, Ogg, FLAC and MP3
* sounds are kept, anything else is turned down, as is a body past 32 MiB.
*/
readonly "addMedia": {
    <Config extends OperationConfig | undefined = undefined>(folder: (typeof AddMediaPathParams.Encoded)["folder"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<AddMedia201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddMedia400", AddMedia400>, R>;
    <Config extends OperationConfig | undefined = undefined>(folder: (typeof AddMediaPathParams.Encoded)["folder"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<AddMedia201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AddMedia400", AddMedia400>, R>;
  }
  /**
* A picture, video or sound, served with the type its bytes show.
*/
readonly "readMedia": {
    <Config extends OperationConfig | undefined = undefined>(folder: (typeof ReadMediaPathParams.Encoded)["folder"], name: (typeof ReadMediaPathParams.Encoded)["name"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadMedia400", ReadMedia400> | TaverneApiError<"ReadMedia404", ReadMedia404>, R>;
    <Config extends OperationConfig | undefined = undefined>(folder: (typeof ReadMediaPathParams.Encoded)["folder"], name: (typeof ReadMediaPathParams.Encoded)["name"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadMedia400", ReadMedia400> | TaverneApiError<"ReadMedia404", ReadMedia404>, R>;
  }
  /**
* A picture, video or sound, served with the type its bytes show.
*/
readonly "readMediaStream": (folder: (typeof ReadMediaPathParams.Encoded)["folder"], name: (typeof ReadMediaPathParams.Encoded)["name"]) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
  /**
* Deletes a picture, video or sound. A message that names it goes without.
*/
readonly "deleteMedia": {
    <Config extends OperationConfig | undefined = undefined>(folder: (typeof DeleteMediaPathParams.Encoded)["folder"], name: (typeof DeleteMediaPathParams.Encoded)["name"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteMedia400", DeleteMedia400> | TaverneApiError<"DeleteMedia404", DeleteMedia404>, R>;
    <Config extends OperationConfig | undefined = undefined>(folder: (typeof DeleteMediaPathParams.Encoded)["folder"], name: (typeof DeleteMediaPathParams.Encoded)["name"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteMedia400", DeleteMedia400> | TaverneApiError<"DeleteMedia404", DeleteMedia404>, R>;
  }
  /**
* The vector storage settings, each at SillyTavern's default where
* `settings.json` holds none.
*/
readonly "showVectorSettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ShowVectorSettings200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ShowVectorSettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Changes the vector storage settings named, and leaves the rest.
* 
* They are kept in `settings.json` where SillyTavern keeps them, so both
* read the same.
*/
readonly "changeVectorSettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeVectorSettingsRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ChangeVectorSettings200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeVectorSettings400", ChangeVectorSettings400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof ChangeVectorSettingsRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ChangeVectorSettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeVectorSettings400", ChangeVectorSettings400>, R>;
  }
  /**
* Exports the SillyTavern user workspace (`default-user/`) as a portable
* `.zip` archive (GDPR Art. 20 data portability).
* 
* Excludes `secrets.json`, `_taverne/` SQLite caches, hidden dotfiles, temp
* files, and symlinks so the archive is safe to download and drop directly
* into another SillyTavern or Taverne installation.
*/
readonly "exportWorkspace": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ExportWorkspace400", ExportWorkspace400> | TaverneApiError<"ExportWorkspace500", ExportWorkspace500>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ExportWorkspace400", ExportWorkspace400> | TaverneApiError<"ExportWorkspace500", ExportWorkspace500>, R>;
  }
  /**
* Exports the SillyTavern user workspace (`default-user/`) as a portable
* `.zip` archive (GDPR Art. 20 data portability).
* 
* Excludes `secrets.json`, `_taverne/` SQLite caches, hidden dotfiles, temp
* files, and symlinks so the archive is safe to download and drop directly
* into another SillyTavern or Taverne installation.
*/
readonly "exportWorkspaceStream": () => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
  /**
* Imports a SillyTavern `.zip` workspace backup into `default-user/`.
* 
* Accepts both `default-user/<kind>/...` and root-level `<kind>/...` layouts.
* Rejects path traversal and archives exceeding entry or uncompressed size
* limits, and always skips `secrets.json`, `_taverne/`, hidden dotfiles,
* macOS resource forks, and symlinks. Announces a `resync` event so connected
* clients reload immediately.
*/
readonly "importWorkspace": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ImportWorkspace200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ImportWorkspace400", ImportWorkspace400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ImportWorkspace200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ImportWorkspace400", ImportWorkspace400>, R>;
  }
  /**
* Every lorebook, and the lorebooks every chat draws on.
*/
readonly "listWorlds": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListWorlds200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListWorlds200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Picks the lorebooks every chat draws on, `world_info.globalSelect`.
*/
readonly "pickGlobalWorlds": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof PickGlobalWorldsRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof PickGlobalWorldsRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Reads the global World Info scan, budget, and ordering settings.
*/
readonly "readWorldSettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ReadWorldSettings200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ReadWorldSettings200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Updates the global World Info scan, budget, and ordering settings.
*/
readonly "saveWorldSettings": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof SaveWorldSettingsRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof SaveWorldSettingsRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* One lorebook, as its file holds it.
* 
* Every key of the file comes back, so that a client can send it back
* unchanged, entries taverne knows nothing about included.
*/
readonly "readWorld": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ReadWorldPathParams.Encoded)["name"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ReadWorld200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadWorld404", ReadWorld404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ReadWorldPathParams.Encoded)["name"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ReadWorld200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadWorld404", ReadWorld404>, R>;
  }
  /**
* Writes a lorebook, over a lorebook of that name if there is one.
* 
* The body is a world file: an object whose `entries` is an object of
* entries, one key per entry, as SillyTavern writes them. A body of another
* shape is refused rather than written, because SillyTavern reads such a file
* as a lorebook with no entries at all.
*/
readonly "saveWorld": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof SaveWorldPathParams.Encoded)["name"], options: { readonly payload: typeof SaveWorldRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SaveWorld400", SaveWorld400>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof SaveWorldPathParams.Encoded)["name"], options: { readonly payload: typeof SaveWorldRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SaveWorld400", SaveWorld400>, R>;
  }
  /**
* Deletes a lorebook and cleans up references in global selection, `charLore`,
* and persona lorebooks.
*/
readonly "deleteWorld": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof DeleteWorldPathParams.Encoded)["name"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<void, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteWorld404", DeleteWorld404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof DeleteWorldPathParams.Encoded)["name"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<void, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"DeleteWorld404", DeleteWorld404>, R>;
  }
  /**
* Renames a lorebook and updates references in global selection, `charLore`,
* and persona lorebooks.
*/
readonly "renameWorld": {
    <Config extends OperationConfig | undefined = undefined>(name: (typeof RenameWorldPathParams.Encoded)["name"], options: { readonly payload: typeof RenameWorldRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<RenameWorld200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RenameWorld400", RenameWorld400> | TaverneApiError<"RenameWorld404", RenameWorld404> | TaverneApiError<"RenameWorld409", RenameWorld409>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof RenameWorldPathParams.Encoded)["name"], options: { readonly payload: typeof RenameWorldRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<RenameWorld200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RenameWorld400", RenameWorld400> | TaverneApiError<"RenameWorld404", RenameWorld404> | TaverneApiError<"RenameWorld409", RenameWorld409>, R>;
  }
}

export interface TaverneApiError<Tag extends string, E> {
  readonly _tag: Tag
  readonly request: HttpClientRequest.HttpClientRequest
  readonly response: HttpClientResponse.HttpClientResponse
  readonly cause: E
}

class TaverneApiErrorImpl extends Data.Error<{
  _tag: string
  cause: any
  request: HttpClientRequest.HttpClientRequest
  response: HttpClientResponse.HttpClientResponse
}> {}

export const TaverneApiError = <Tag extends string, E>(
  tag: Tag,
  cause: E,
  response: HttpClientResponse.HttpClientResponse,
): TaverneApiError<Tag, E> =>
  new TaverneApiErrorImpl({
    _tag: tag,
    cause,
    response,
    request: response.request,
  }) as any

