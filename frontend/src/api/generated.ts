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

export type Code = "bad_request" | "not_found" | "forbidden" | "conflict" | "internal" | "upstream"

export const Code = Schema.Literals(["bad_request", "not_found", "forbidden", "conflict", "internal", "upstream"]).annotate({ "description": "What kind of failure an answer reports. A client branches on the code, and\nthe status of the answer follows from it.", "identifier": "Code" })

export type Error = { readonly "code": Code, readonly "message": string } & { readonly [x: string]: Schema.Json }

export const Error = Schema.StructWithRest(Schema.Struct({ "code": Code, "message": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Why a request failed. The code says what kind of failure it is, the message\nis for a person to read.", "identifier": "Error" })

export type Failure = { readonly "error": Error } & { readonly [x: string]: Schema.Json }

export const Failure = Schema.StructWithRest(Schema.Struct({ "error": Error }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The body of every failed answer, whatever the route and whatever went\nwrong: `{\"error\":{\"code\":\"not_found\",\"message\":\"...\"}}`.", "identifier": "Failure" })

export type Backgrounds_Named = { readonly "name": string } & { readonly [x: string]: Schema.Json }

export const Backgrounds_Named = Schema.StructWithRest(Schema.Struct({ "name": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The file name a background is stored under.", "identifier": "backgrounds.Named" })

export type Characters_Entry = { readonly "create_date"?: Schema.Json, readonly "fav": boolean, readonly "modified": number, readonly "name": string, readonly "size": number, readonly "stem": string, readonly "tag_ids": globalThis.ReadonlyArray<string>, readonly "tags": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Characters_Entry = Schema.StructWithRest(Schema.Struct({ "create_date": Schema.optionalKey(Schema.Json.annotate({ "expected": "JSON value", "description": "The card's `create_date`, in whichever form the card holds it: an ISO\ntime from a recent SillyTavern, other text or a number from older ones." })), "fav": Schema.Boolean.annotate({ "description": "Whether the card is a favourite." }), "modified": Schema.Number.annotate({ "description": "The PNG's last change, in milliseconds since the Unix epoch.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })), "name": Schema.String, "size": Schema.Number.annotate({ "description": "The PNG's length in bytes.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "stem": Schema.String.annotate({ "description": "The card's file name without `.png`, which names the character in\nevery other route." }), "tag_ids": Schema.Array(Schema.String).annotate({ "description": "The ids of the tags the settings give the character, which the tags\nroutes name." }), "tags": Schema.Array(Schema.String) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A character as the list shows it, read from the index rather than the PNG.", "identifier": "characters.Entry" })

export type Characters_Listed = { readonly "characters": globalThis.ReadonlyArray<Characters_Entry>, readonly "total": number } & { readonly [x: string]: Schema.Json }

export const Characters_Listed = Schema.StructWithRest(Schema.Struct({ "characters": Schema.Array(Characters_Entry), "total": Schema.Number.annotate({ "description": "How many characters match, on every page together." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One page of the characters that match.", "identifier": "characters.Listed" })

export type Characters_Shown = { readonly "card": { readonly [x: string]: Schema.Json }, readonly "stem": string } & { readonly [x: string]: Schema.Json }

export const Characters_Shown = Schema.StructWithRest(Schema.Struct({ "card": Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })).annotate({ "description": "The card as SillyTavern writes it: the V2 fields in `data`, their V1\ncopies at the top, and every key taverne does not know where the card\nheld it." }), "stem": Schema.String.annotate({ "description": "The card's file name without `.png`." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A character's card.", "identifier": "characters.Shown" })

export type Characters_Doomed = { readonly "characters": globalThis.ReadonlyArray<string>, readonly "chats"?: boolean } & { readonly [x: string]: Schema.Json }

export const Characters_Doomed = Schema.StructWithRest(Schema.Struct({ "characters": Schema.Array(Schema.String).annotate({ "description": "The stems of the cards." }), "chats": Schema.optionalKey(Schema.Boolean.annotate({ "description": "Deletes their chats folders too, else they stay." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Characters to delete together.", "identifier": "characters.Doomed" })

export type Characters_Linked = { readonly "url": string } & { readonly [x: string]: Schema.Json }

export const Characters_Linked = Schema.StructWithRest(Schema.Struct({ "url": Schema.String.annotate({ "description": "A character's page on Chub, JanitorAI, Pygmalion, RisuRealm or AI\nCharacter Cards, or a PNG or JSON card on Discord's CDN, catbox or raw\nGitHub." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The page of a card site to import the character from.", "identifier": "characters.Linked" })

export type Chats_Summary = { readonly "last_date": Schema.Json, readonly "last_message": string, readonly "messages": number, readonly "name": string, readonly "size": string } & { readonly [x: string]: Schema.Json }

export const Chats_Summary = Schema.StructWithRest(Schema.Struct({ "last_date": Schema.Json.annotate({ "expected": "JSON value", "description": "When the last message was sent, in whichever form the file holds it." }), "last_message": Schema.String.annotate({ "description": "The text of the last message." }), "messages": Schema.Number.annotate({ "description": "How many messages it holds." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "name": Schema.String.annotate({ "description": "The file name without `.jsonl`, which every other route names the\nchat by." }), "size": Schema.String.annotate({ "description": "The file's length, as SillyTavern formats it: `1.21KB`." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One chat, as a list shows it.", "identifier": "chats.Summary" })

export type Chats_Started = { readonly "greeting"?: number, readonly "name"?: string | null } & { readonly [x: string]: Schema.Json }

export const Chats_Started = Schema.StructWithRest(Schema.Struct({ "greeting": Schema.optionalKey(Schema.Number.annotate({ "description": "Which greeting opens the chat: 0 for the card's first message, then\nthe alternate greetings in order. An empty first message is not one." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))), "name": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The chat's file name without `.jsonl`, less what no file name can\nhold; SillyTavern's `<character> - <date>` when left out." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "How to start a chat.", "identifier": "chats.Started" })

export type Chats_Named = { readonly "name": string, readonly "revision": string } & { readonly [x: string]: Schema.Json }

export const Chats_Named = Schema.StructWithRest(Schema.Struct({ "name": Schema.String, "revision": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A chat and the revision a change to it names.", "identifier": "chats.Named" })

export type Chats_Page = { readonly "header"?: Schema.Json, readonly "messages": globalThis.ReadonlyArray<Schema.Json>, readonly "revision": string, readonly "start": number, readonly "total": number } & { readonly [x: string]: Schema.Json }

export const Chats_Page = Schema.StructWithRest(Schema.Struct({ "header": Schema.optionalKey(Schema.Json.annotate({ "expected": "JSON value", "description": "The chat's first line, `chat_metadata` and all, or nothing for a file\nthat has none." })), "messages": Schema.Array(Schema.Json.annotate({ "expected": "JSON value" })).annotate({ "description": "The messages, every key as the file holds it." }), "revision": Schema.String.annotate({ "description": "What every change to the chat sends back, so that a change made\nagainst an older read is refused." }), "start": Schema.Number.annotate({ "description": "The index of the page's first message." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "total": Schema.Number.annotate({ "description": "How many messages the whole chat holds." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One page of a chat.", "identifier": "chats.Page" })

export type Chats_Background = { readonly "name"?: string | null } & { readonly [x: string]: Schema.Json }

export const Chats_Background = Schema.StructWithRest(Schema.Struct({ "name": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The file name of a background, or nothing to show the chat on the\nbackground every chat is shown on." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Which background a chat is shown on.", "identifier": "chats.Background" })

export type Attachments_FileEntry = { readonly "created": number, readonly "name": string, readonly "size": number, readonly "url": string } & { readonly [x: string]: Schema.Json }

export const Attachments_FileEntry = Schema.StructWithRest(Schema.Struct({ "created": Schema.Number.annotate({ "description": "When it was uploaded, in milliseconds since the Unix epoch.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })), "name": Schema.String.annotate({ "description": "The name it was uploaded under." }), "size": Schema.Number.annotate({ "description": "Its size in bytes.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "url": Schema.String.annotate({ "description": "Where it is served, under `/api`." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A file as a message's `extra.files` holds it.", "identifier": "attachments.FileEntry" })

export type Attachments_Medium = "image" | "video" | "audio"

export const Attachments_Medium = Schema.Literals(["image", "video", "audio"]).annotate({ "description": "What kind of media an entry is.", "identifier": "attachments.Medium" })

export type Attachments_MediaEntry = { readonly "type": Attachments_Medium, readonly "url": string } & { readonly [x: string]: Schema.Json }

export const Attachments_MediaEntry = Schema.StructWithRest(Schema.Struct({ "type": Attachments_Medium, "url": Schema.String.annotate({ "description": "Where it is served, under `/api`." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A picture, video or sound as a message's `extra.media` holds it.", "identifier": "attachments.MediaEntry" })

export type Attachments_Attached = { readonly "files"?: globalThis.ReadonlyArray<Attachments_FileEntry>, readonly "media"?: globalThis.ReadonlyArray<Attachments_MediaEntry> } & { readonly [x: string]: Schema.Json }

export const Attachments_Attached = Schema.StructWithRest(Schema.Struct({ "files": Schema.optionalKey(Schema.Array(Attachments_FileEntry)), "media": Schema.optionalKey(Schema.Array(Attachments_MediaEntry)) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "What a new message carries besides its text: entries an upload answered\nwith.", "identifier": "attachments.Attached" })

export type Chats_Posted = { readonly "attachments"?: Attachments_Attached, readonly "hidden"?: boolean, readonly "is_user"?: boolean, readonly "name": string, readonly "revision": string, readonly "text": string } & { readonly [x: string]: Schema.Json }

export const Chats_Posted = Schema.StructWithRest(Schema.Struct({ "attachments": Schema.optionalKey(Schema.suspend((): Schema.Codec<Attachments_Attached> => Attachments_Attached).annotate({ "description": "What it carries besides its text." })), "hidden": Schema.optionalKey(Schema.Boolean.annotate({ "description": "Whether to keep it out of the prompt." })), "is_user": Schema.optionalKey(Schema.Boolean.annotate({ "description": "Whether the user sent it, rather than the character." })), "name": Schema.String.annotate({ "description": "The name it is sent under." }), "revision": Schema.String.annotate({ "description": "The revision the chat was last read at." }), "text": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A message to add at the end of a chat.", "identifier": "chats.Posted" })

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

export type Chats_Renamed = { readonly "name": string, readonly "revision": string } & { readonly [x: string]: Schema.Json }

export const Chats_Renamed = Schema.StructWithRest(Schema.Struct({ "name": Schema.String, "revision": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A new name for a chat.", "identifier": "chats.Renamed" })

export type Chats_Locked = { readonly "avatar"?: string | null } & { readonly [x: string]: Schema.Json }

export const Chats_Locked = Schema.StructWithRest(Schema.Struct({ "avatar": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The avatar of a persona, or nothing to leave the chat to the default\npersona." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Which persona a chat is written with.", "identifier": "chats.Locked" })

export type Reply_Kind = "send" | "regenerate" | "swipe" | "continue"

export const Reply_Kind = Schema.Literals(["send", "regenerate", "swipe", "continue"]).annotate({ "description": "What the reply does.", "identifier": "reply.Kind" })

export type Reply_Asked = { readonly "attachments"?: Attachments_Attached, readonly "kind"?: Reply_Kind, readonly "model"?: string | null, readonly "revision": string, readonly "text"?: string } & { readonly [x: string]: Schema.Json }

export const Reply_Asked = Schema.StructWithRest(Schema.Struct({ "attachments": Schema.optionalKey(Schema.suspend((): Schema.Codec<Attachments_Attached> => Attachments_Attached).annotate({ "description": "What the user's new message carries besides its text, for `send`." })), "kind": Schema.optionalKey(Reply_Kind), "model": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The model to ask, over the one the selected preset names." })), "revision": Schema.String.annotate({ "description": "The revision the chat was last read at." }), "text": Schema.optionalKey(Schema.String.annotate({ "description": "The user's new message, for `send`. Empty sends none." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A reply to ask for.", "identifier": "reply.Asked" })

export type Reply_Origin = { readonly "identifier": string, readonly "kind": "prompt" } & { readonly [x: string]: Schema.Json } | { readonly "kind": "new_chat" } & { readonly [x: string]: Schema.Json } | { readonly "kind": "new_example_chat" } & { readonly [x: string]: Schema.Json } | { readonly "block": number, readonly "kind": "example", readonly "message": number } & { readonly [x: string]: Schema.Json } | { readonly "index": number, readonly "kind": "chat_message" } & { readonly [x: string]: Schema.Json } | { readonly "depth": number, readonly "kind": "at_depth", readonly "parts": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json } | { readonly "kind": "empty_user_message" } & { readonly [x: string]: Schema.Json } | { readonly "kind": "continue_nudge" } & { readonly [x: string]: Schema.Json } | { readonly "index": number, readonly "kind": "continue_prefill" } & { readonly [x: string]: Schema.Json } | { readonly "kind": "assistant_prefill" } & { readonly [x: string]: Schema.Json }

export const Reply_Origin = Schema.Union([Schema.StructWithRest(Schema.Struct({ "identifier": Schema.String, "kind": Schema.Literal("prompt") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A prompt or marker of the preset, by its identifier." }), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("new_chat") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("new_example_chat") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]), Schema.StructWithRest(Schema.Struct({ "block": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "kind": Schema.Literal("example"), "message": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One message of a block of the card's dialogue examples." }), Schema.StructWithRest(Schema.Struct({ "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "kind": Schema.Literal("chat_message") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A message of the chat, by its index." }), Schema.StructWithRest(Schema.Struct({ "depth": Schema.Number.annotate({ "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })), "kind": Schema.Literal("at_depth"), "parts": Schema.Array(Schema.String) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Texts injected `depth` messages from the end of the chat." }), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("empty_user_message") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("continue_nudge") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]), Schema.StructWithRest(Schema.Struct({ "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "kind": Schema.Literal("continue_prefill") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The message to continue, by its index, sent last." }), Schema.StructWithRest(Schema.Struct({ "kind": Schema.Literal("assistant_prefill") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))])], { mode: "oneOf" }).annotate({ "description": "What put a message in the prompt.", "identifier": "reply.Origin" })

export type Reply_CacheBreak = { readonly "at": number, readonly "now"?: Reply_Origin | null, readonly "was": Reply_Origin } & { readonly [x: string]: Schema.Json }

export const Reply_CacheBreak = Schema.StructWithRest(Schema.Struct({ "at": Schema.Number.annotate({ "description": "The index of the first message that differs." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "now": Schema.optionalKey(Schema.Union([Schema.suspend((): Schema.Codec<Reply_Origin> => Reply_Origin).annotate({ "description": "What put it there now, nothing when the prompt ends sooner." }), Schema.Null], { mode: "oneOf" })), "was": Schema.suspend((): Schema.Codec<Reply_Origin> => Reply_Origin).annotate({ "description": "What put the message there in the earlier prompt." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Where the prompt stopped starting with the one the chat sent last, ahead\nof the deepest cache breakpoint, so the provider could not read the whole\ncached prefix back.", "identifier": "reply.CacheBreak" })

export type Reply_Ended = "stop" | "length" | "refused" | "stopped" | "failed"

export const Reply_Ended = Schema.Literals(["stop", "length", "refused", "stopped", "failed"]).annotate({ "description": "Why a reply ended.", "identifier": "reply.Ended" })

export type Reply_LeftOut = { readonly "message": number, readonly "reason": string, readonly "url": string } & { readonly [x: string]: Schema.Json }

export const Reply_LeftOut = Schema.StructWithRest(Schema.Struct({ "message": Schema.Number.annotate({ "description": "The index in the chat of the message that carries it." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "reason": Schema.String, "url": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "An attachment the prompt goes without, and why.", "identifier": "reply.LeftOut" })

export type Reply_Used = { readonly "cached": number, readonly "completion": number, readonly "prompt": number } & { readonly [x: string]: Schema.Json }

export const Reply_Used = Schema.StructWithRest(Schema.Struct({ "cached": Schema.Number.annotate({ "description": "The tokens of the prompt read from the provider's cache.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "completion": Schema.Number.annotate({ "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "prompt": Schema.Number.annotate({ "description": "Every token of the prompt, cached or not.", "format": "int64" }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The tokens a reply was billed for.", "identifier": "reply.Used" })

export type Reply_Streamed = { readonly "index": number, readonly "revision": string, readonly "type": "saved" } & { readonly [x: string]: Schema.Json } | { readonly "text": string, readonly "type": "text" } & { readonly [x: string]: Schema.Json } | { readonly "text": string, readonly "type": "reasoning" } & { readonly [x: string]: Schema.Json } | { readonly "cache_break"?: Reply_CacheBreak | null, readonly "error"?: Error | null, readonly "finish": Reply_Ended, readonly "index"?: number | null, readonly "left_out": globalThis.ReadonlyArray<Reply_LeftOut>, readonly "message"?: { readonly [x: string]: Schema.Json } | null, readonly "revision": string, readonly "swipe"?: number | null, readonly "usage"?: Reply_Used | null, readonly "type": "done" } & { readonly [x: string]: Schema.Json }

export const Reply_Streamed = Schema.Union([Schema.StructWithRest(Schema.Struct({ "index": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "revision": Schema.String, "type": Schema.Literal("saved") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The `saved` event: the user's message is in the chat." }), Schema.StructWithRest(Schema.Struct({ "text": Schema.String, "type": Schema.Literal("text") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A `text` or `reasoning` event: the next piece of the reply." }), Schema.StructWithRest(Schema.Struct({ "text": Schema.String, "type": Schema.Literal("reasoning") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A `text` or `reasoning` event: the next piece of the reply." }), Schema.StructWithRest(Schema.Struct({ "cache_break": Schema.optionalKey(Schema.Union([Reply_CacheBreak, Schema.Null], { mode: "oneOf" })), "error": Schema.optionalKey(Schema.Union([Schema.suspend((): Schema.Codec<Error> => Error).annotate({ "description": "What went wrong, with the provider or with saving. What arrived before\nit is saved all the same." }), Schema.Null], { mode: "oneOf" })), "finish": Reply_Ended, "index": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "The index of the message the reply went into, nothing when no text\narrived and the chat is as it was." })), "left_out": Schema.Array(Reply_LeftOut).annotate({ "description": "The attachments the prompt went without, and why." }), "message": Schema.optionalKey(Schema.Union([Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" })), Schema.Null]).annotate({ "description": "The message as the chat file now holds it." })), "revision": Schema.String.annotate({ "description": "The chat's revision now, which the next change sends." }), "swipe": Schema.optionalKey(Schema.Union([Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), Schema.Null]).annotate({ "description": "The swipe the reply became, for `swipe`." })), "usage": Schema.optionalKey(Schema.Union([Reply_Used, Schema.Null], { mode: "oneOf" })), "type": Schema.Literal("done") }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The `done` event, which ends the stream: the chat as the reply left it." })], { mode: "oneOf" }).annotate({ "description": "One event of the reply's stream, as the event's data. Its `type` is the\nevent's name, so a client that reads only the data can tell `saved` from\n`done` and `text` from `reasoning`.", "identifier": "reply.Streamed" })

export type Reply_Shown = { readonly "content": string, readonly "name"?: string | null, readonly "role": string, readonly "source": Reply_Origin, readonly "tokens": number } & { readonly [x: string]: Schema.Json }

export const Reply_Shown = Schema.StructWithRest(Schema.Struct({ "content": Schema.String, "name": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The name a dialogue example carries, which the provider is not sent." })), "role": Schema.String.annotate({ "description": "`system`, `user` or `assistant`." }), "source": Reply_Origin, "tokens": Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One message of the prompt and what put it there.", "identifier": "reply.Shown" })

export type Reply_Prompt = { readonly "exceeded"?: string | null, readonly "left_out": globalThis.ReadonlyArray<Reply_LeftOut>, readonly "messages": globalThis.ReadonlyArray<Reply_Shown>, readonly "model": string, readonly "tokens": number } & { readonly [x: string]: Schema.Json }

export const Reply_Prompt = Schema.StructWithRest(Schema.Struct({ "exceeded": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The preset prompt the budget ran out on, when it did. The prompt holds\nwhat fitted before it." })), "left_out": Schema.Array(Reply_LeftOut).annotate({ "description": "The attachments the prompt goes without, and why." }), "messages": Schema.Array(Reply_Shown), "model": Schema.String, "tokens": Schema.Number.annotate({ "description": "What the prompt costs against the preset's budget." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The prompt a reply would be asked with, as the provider would get it.", "identifier": "reply.Prompt" })

export type Chats_Linked = { readonly "name"?: string | null } & { readonly [x: string]: Schema.Json }

export const Chats_Linked = Schema.StructWithRest(Schema.Struct({ "name": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The name of a lorebook, or nothing to leave the chat without one." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Which lorebook a chat draws on.", "identifier": "chats.Linked" })

export type Chats_Imported = { readonly "names": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Chats_Imported = Schema.StructWithRest(Schema.Struct({ "names": Schema.Array(Schema.String).annotate({ "description": "Their names, in the order the file holds them." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The chats an import made.", "identifier": "chats.Imported" })

export type Characters_Renamed = { readonly "name": string } & { readonly [x: string]: Schema.Json }

export const Characters_Renamed = Schema.StructWithRest(Schema.Struct({ "name": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The new name of a character.", "identifier": "characters.Renamed" })

export type Worlds_Linked = { readonly "name"?: string | null } & { readonly [x: string]: Schema.Json }

export const Worlds_Linked = Schema.StructWithRest(Schema.Struct({ "name": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The name of a lorebook, or nothing to leave it linked to none." })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Which lorebook something is linked to.", "identifier": "worlds.Linked" })

export type Chats_RecentChat = { readonly "last_date": Schema.Json, readonly "last_message": string, readonly "messages": number, readonly "name": string, readonly "size": string, readonly "card": string } & { readonly [x: string]: Schema.Json }

export const Chats_RecentChat = Schema.StructWithRest(Schema.Struct({ "last_date": Schema.Json.annotate({ "expected": "JSON value", "description": "When the last message was sent, in whichever form the file holds it." }), "last_message": Schema.String.annotate({ "description": "The text of the last message." }), "messages": Schema.Number.annotate({ "description": "How many messages it holds." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "name": Schema.String.annotate({ "description": "The file name without `.jsonl`, which every other route names the\nchat by." }), "size": Schema.String.annotate({ "description": "The file's length, as SillyTavern formats it: `1.21KB`." }), "card": Schema.String.annotate({ "description": "The card's file name without `.png`." }) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "One chat of any card.", "identifier": "chats.RecentChat" })

export type Chats_Found = { readonly "card"?: string | null, readonly "chat": string, readonly "group"?: string | null, readonly "message": number, readonly "text": string } & { readonly [x: string]: Schema.Json }

export const Chats_Found = Schema.StructWithRest(Schema.Struct({ "card": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The card whose chat it is, for a character's chat." })), "chat": Schema.String, "group": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The id of the group whose chat it is, for a group chat." })), "message": Schema.Number.annotate({ "description": "The message's index in the chat, as the message routes take it." }).check(Schema.isInt().annotate({ "expected": "an integer" })).check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" })), "text": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A message that matched a search.", "identifier": "chats.Found" })

export type Status = "ok"

export const Status = Schema.Literal("ok").annotate({ "description": "How the server is doing. There is one answer: a server that is not up\nanswers nothing at all.", "identifier": "Status" })

export type Health = { readonly "status": Status } & { readonly [x: string]: Schema.Json }

export const Health = Schema.StructWithRest(Schema.Struct({ "status": Status }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The answer to a health check.", "identifier": "Health" })

export type Keys_Origin = "environment" | "stored"

export const Keys_Origin = Schema.Literals(["environment", "stored"]).annotate({ "description": "Where the key in use comes from.", "identifier": "keys.Origin" })

export type Keys_Shown = { readonly "hint"?: string | null, readonly "origin"?: Keys_Origin | null } & { readonly [x: string]: Schema.Json }

export const Keys_Shown = Schema.StructWithRest(Schema.Struct({ "hint": Schema.optionalKey(Schema.Union([Schema.String, Schema.Null]).annotate({ "description": "The key in use masked as SillyTavern shows it, `*******abc`, or nothing\nwhen there is none." })), "origin": Schema.optionalKey(Schema.Union([Schema.suspend((): Schema.Codec<Keys_Origin> => Keys_Origin).annotate({ "description": "Where the key in use comes from, or nothing when there is none." }), Schema.Null], { mode: "oneOf" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Whether a key is in use, never the key itself.", "identifier": "keys.Shown" })

export type Keys_Given = { readonly "key": string } & { readonly [x: string]: Schema.Json }

export const Keys_Given = Schema.StructWithRest(Schema.Struct({ "key": Schema.String }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "A key to use from now on.", "identifier": "keys.Given" })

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

export type Stats_Usage = { readonly "chat_size"?: number | null, readonly "date_first_chat"?: number | null, readonly "date_last_chat"?: number | null, readonly "non_user_msg_count"?: number | null, readonly "non_user_word_count"?: number | null, readonly "total_gen_time"?: number | null, readonly "total_swipe_count"?: number | null, readonly "user_msg_count"?: number | null, readonly "user_word_count"?: number | null } & { readonly [x: string]: Schema.Json }

export const Stats_Usage = Schema.StructWithRest(Schema.Struct({ "chat_size": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "The bytes of every chat file together.", "format": "int64" })), "date_first_chat": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "When the user first wrote, in milliseconds since the Unix epoch;\n`253402300799999`, the last moment of the year 9999, before that.", "format": "int64" })), "date_last_chat": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "The last change of the newest chat, in milliseconds since the Unix\nepoch; `0` without chats.", "format": "int64" })), "non_user_msg_count": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "The other messages, each swipe counted as a message.", "format": "int64" })), "non_user_word_count": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "format": "int64" })), "total_gen_time": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "Milliseconds spent generating the character's messages and swipes.", "format": "int64" })), "total_swipe_count": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "format": "int64" })), "user_msg_count": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "The user's messages, each swipe counted as a message.", "format": "int64" })), "user_word_count": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "format": "int64" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "How much one character was chatted with. A count is `null` where\nSillyTavern's own tally of it came to no number.", "identifier": "stats.Usage" })

export type Stats_Shown = { readonly "characters": { readonly [x: string]: Stats_Usage }, readonly "timestamp"?: number | null } & { readonly [x: string]: Schema.Json }

export const Stats_Shown = Schema.StructWithRest(Schema.Struct({ "characters": Schema.Record(Schema.String, Stats_Usage).annotate({ "description": "By the stem of the character's card." }).check(Schema.isPropertyNames(Schema.String).annotate({ "expected": "an object with property names matching the schema" })), "timestamp": Schema.optionalKey(Schema.Union([Schema.Int, Schema.Null]).annotate({ "description": "When the stats were last worked out or changed, in milliseconds since\nthe Unix epoch.", "format": "int64" })) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "The usage of every character.", "identifier": "stats.Shown" })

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

export type Worlds_Listed = { readonly "global": globalThis.ReadonlyArray<string>, readonly "names": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Worlds_Listed = Schema.StructWithRest(Schema.Struct({ "global": Schema.Array(Schema.String).annotate({ "description": "The names in `world_info.globalSelect`, whether or not a file of each\nname is there." }), "names": Schema.Array(Schema.String) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Every lorebook of the `worlds` folder, and the ones picked for every chat.", "identifier": "worlds.Listed" })

export type Worlds_Global = { readonly "names": globalThis.ReadonlyArray<string> } & { readonly [x: string]: Schema.Json }

export const Worlds_Global = Schema.StructWithRest(Schema.Struct({ "names": Schema.Array(Schema.String) }), [Schema.Record(Schema.String, Schema.Json.annotate({ "expected": "JSON value" }))]).annotate({ "description": "Which lorebooks every chat draws on.", "identifier": "worlds.Global" })

export type ListBackgrounds200 = globalThis.ReadonlyArray<string>

export const ListBackgrounds200 = Schema.Array(Schema.String)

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

export type ReadBackgroundThumbnailPathParams = { readonly "name": string }

export const ReadBackgroundThumbnailPathParams = Schema.Struct({ "name": Schema.String })

export type ReadBackgroundThumbnail404 = Failure

export const ReadBackgroundThumbnail404 = Failure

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

export type ExportChatParams = { readonly "format"?: "txt" | "jsonl" }

export const ExportChatParams = Schema.Struct({ "format": Schema.optionalKey(Schema.Literals(["txt", "jsonl"]).annotate({ "description": "The form an export takes." })) })

export type ExportChatPathParams = { readonly "card": string, readonly "chat": string }

export const ExportChatPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type ExportChat404 = Failure

export const ExportChat404 = Failure

export type AppendMessagePathParams = { readonly "card": string, readonly "chat": string }

export const AppendMessagePathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type AppendMessageRequestJson = Chats_Posted

export const AppendMessageRequestJson = Chats_Posted

export type AppendMessage201 = Chats_Added

export const AppendMessage201 = Chats_Added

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

export type DeleteMessageParams = { readonly "revision": string }

export const DeleteMessageParams = Schema.Struct({ "revision": Schema.String })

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

export type LockChatPersonaPathParams = { readonly "card": string, readonly "chat": string }

export const LockChatPersonaPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type LockChatPersonaRequestJson = Chats_Locked

export const LockChatPersonaRequestJson = Chats_Locked

export type LockChatPersona404 = Failure

export const LockChatPersona404 = Failure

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

export type LinkChatWorldPathParams = { readonly "card": string, readonly "chat": string }

export const LinkChatWorldPathParams = Schema.Struct({ "card": Schema.String, "chat": Schema.String })

export type LinkChatWorldRequestJson = Chats_Linked

export const LinkChatWorldRequestJson = Chats_Linked

export type LinkChatWorld404 = Failure

export const LinkChatWorld404 = Failure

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

export type RecentChatsParams = { readonly "limit"?: number }

export const RecentChatsParams = Schema.Struct({ "limit": Schema.optionalKey(Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))) })

export type RecentChats200 = globalThis.ReadonlyArray<Chats_RecentChat>

export const RecentChats200 = Schema.Array(Chats_RecentChat)

export type SearchChatsParams = { readonly "q": string, readonly "limit"?: number }

export const SearchChatsParams = Schema.Struct({ "q": Schema.String, "limit": Schema.optionalKey(Schema.Int.check(Schema.isGreaterThanOrEqualTo(0).annotate({ "expected": "a value greater than or equal to 0" }))) })

export type SearchChats200 = globalThis.ReadonlyArray<Chats_Found>

export const SearchChats200 = Schema.Array(Chats_Found)

export type Health200 = Health

export const Health200 = Health

export type ShowKey200 = Keys_Shown

export const ShowKey200 = Keys_Shown

export type SetKeyRequestJson = Keys_Given

export const SetKeyRequestJson = Keys_Given

export type SetKey200 = Keys_Shown

export const SetKey200 = Keys_Shown

export type SetKey400 = Failure

export const SetKey400 = Failure

export type ClearKey200 = Keys_Shown

export const ClearKey200 = Keys_Shown

export type ListModels200 = Models_Listed

export const ListModels200 = Models_Listed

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

export type ChangePresetPromptPathParams = { readonly "name": string, readonly "identifier": string }

export const ChangePresetPromptPathParams = Schema.Struct({ "name": Schema.String, "identifier": Schema.String })

export type ChangePresetPromptRequestJson = Presets_Changed

export const ChangePresetPromptRequestJson = Presets_Changed

export type ChangePresetPrompt404 = Failure

export const ChangePresetPrompt404 = Failure

export type ReadStats200 = Stats_Shown

export const ReadStats200 = Stats_Shown

export type RecalculateStats200 = Stats_Shown

export const RecalculateStats200 = Stats_Shown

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

export type ListWorlds200 = Worlds_Listed

export const ListWorlds200 = Worlds_Listed

export type PickGlobalWorldsRequestJson = Worlds_Global

export const PickGlobalWorldsRequestJson = Worlds_Global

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
    "listBackgrounds": (options: Parameters<TaverneApi["listBackgrounds"]>[0]) => HttpClientRequest.get("/api/backgrounds").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListBackgrounds200),
      orElse: unexpectedStatus
    }))
    ),
    "readBackground": (name, options: Parameters<TaverneApi["readBackground"]>[1]) => __makePathRequest(HttpClientRequest.get, [name], () => "/api/backgrounds/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeBinary,
      "404": decodeError("ReadBackground404", ReadBackground404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readBackgroundStream": (name) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [name], () => "/api/backgrounds/" + __encodePathParam("name", name, "simple", false) + "").pipe(
    Effect.map((request) => request.pipe(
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
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeBinary,
      "404": decodeError("ReadBackgroundThumbnail404", ReadBackgroundThumbnail404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readBackgroundThumbnailStream": (name) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [name], () => "/api/backgrounds/" + __encodePathParam("name", name, "simple", false) + "/thumbnail").pipe(
    Effect.map((request) => request.pipe(
      binaryRequest
    ))
  )),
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
    "appendMessage": (card, chat, options: Parameters<TaverneApi["appendMessage"]>[2]) => __makePathRequest(HttpClientRequest.post, [card, chat], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/chats/" + __encodePathParam("chat", chat, "simple", false) + "/messages").pipe(
    Effect.flatMap((request) => request.pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(AppendMessage201),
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
      HttpClientRequest.setUrlParams({ "revision": options.params["revision"] as any }),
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
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeBinary,
      "404": decodeError("ReadPicture404", ReadPicture404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readPictureStream": (card) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/picture").pipe(
    Effect.map((request) => request.pipe(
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
    "readThumbnail": (card, options: Parameters<TaverneApi["readThumbnail"]>[1]) => __makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/thumbnail").pipe(
    Effect.flatMap((request) => request.pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeBinary,
      "404": decodeError("ReadThumbnail404", ReadThumbnail404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readThumbnailStream": (card) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [card], () => "/api/characters/" + __encodePathParam("card", card, "simple", false) + "/thumbnail").pipe(
    Effect.map((request) => request.pipe(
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
    "recentChats": (options: Parameters<TaverneApi["recentChats"]>[0]) => HttpClientRequest.get("/api/chats/recent").pipe(
      HttpClientRequest.setUrlParams({ "limit": options?.params?.["limit"] as any }),
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(RecentChats200),
      orElse: unexpectedStatus
    }))
    ),
    "searchChats": (options: Parameters<TaverneApi["searchChats"]>[0]) => HttpClientRequest.get("/api/chats/search").pipe(
      HttpClientRequest.setUrlParams({ "q": options.params["q"] as any, "limit": options.params["limit"] as any }),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(SearchChats200),
      orElse: unexpectedStatus
    }))
    ),
    "health": (options: Parameters<TaverneApi["health"]>[0]) => HttpClientRequest.get("/api/health").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(Health200),
      orElse: unexpectedStatus
    }))
    ),
    "showKey": (options: Parameters<TaverneApi["showKey"]>[0]) => HttpClientRequest.get("/api/keys/openrouter").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ShowKey200),
      orElse: unexpectedStatus
    }))
    ),
    "setKey": (options: Parameters<TaverneApi["setKey"]>[0]) => HttpClientRequest.put("/api/keys/openrouter").pipe(
      HttpClientRequest.bodyJsonUnsafe(options.payload),
      withResponse(options.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(SetKey200),
      "400": decodeError("SetKey400", SetKey400),
      orElse: unexpectedStatus
    }))
    ),
    "clearKey": (options: Parameters<TaverneApi["clearKey"]>[0]) => HttpClientRequest.delete("/api/keys/openrouter").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ClearKey200),
      orElse: unexpectedStatus
    }))
    ),
    "listModels": (options: Parameters<TaverneApi["listModels"]>[0]) => HttpClientRequest.get("/api/models").pipe(
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeSuccess(ListModels200),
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
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeBinary,
      "404": decodeError("ReadPersonaPicture404", ReadPersonaPicture404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readPersonaPictureStream": (avatar) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [avatar], () => "/api/personas/" + __encodePathParam("avatar", avatar, "simple", false) + "/picture").pipe(
    Effect.map((request) => request.pipe(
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
      withResponse(options?.config)(HttpClientResponse.matchStatus({
      "2xx": decodeBinary,
      "404": decodeError("ReadPersonaThumbnail404", ReadPersonaThumbnail404),
      orElse: unexpectedStatus
    }))
    ))
  ),
    "readPersonaThumbnailStream": (avatar) => Stream.unwrap(__makePathRequest(HttpClientRequest.get, [avatar], () => "/api/personas/" + __encodePathParam("avatar", avatar, "simple", false) + "/thumbnail").pipe(
    Effect.map((request) => request.pipe(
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
  )
  }
}

export interface TaverneApi<E = HttpClientError.HttpClientError, R = never> {
  readonly httpClient: HttpClient.HttpClient.With<E, R>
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
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ReadBackgroundPathParams.Encoded)["name"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadBackground404", ReadBackground404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ReadBackgroundPathParams.Encoded)["name"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadBackground404", ReadBackground404>, R>;
  }
  /**
* A background in full size.
*/
readonly "readBackgroundStream": (name: (typeof ReadBackgroundPathParams.Encoded)["name"]) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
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
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ReadBackgroundThumbnailPathParams.Encoded)["name"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadBackgroundThumbnail404", ReadBackgroundThumbnail404>, R>;
    <Config extends OperationConfig | undefined = undefined>(name: (typeof ReadBackgroundThumbnailPathParams.Encoded)["name"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadBackgroundThumbnail404", ReadBackgroundThumbnail404>, R>;
  }
  /**
* A background as a small thumbnail, as many pixels as 160 by 90 in the
* picture's own proportions.
* 
* The thumbnail is kept where SillyTavern keeps its own, and made again once
* the background changes after it. A GIF, or a picture taverne cannot read,
* comes back whole.
*/
readonly "readBackgroundThumbnailStream": (name: (typeof ReadBackgroundThumbnailPathParams.Encoded)["name"]) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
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
* `description` or `alternate_greetings`; a field it leaves out stays as it
* is. `extensions` is merged one level deep, so `{"extensions": {"fav": true}}`
* leaves the other extensions in place. A field of the wrong type is taken as
* missing, as SillyTavern reads it. Changing `name` here leaves the file name
* alone; the rename route moves the file.
*/
readonly "changeCharacter": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ChangeCharacterPathParams.Encoded)["card"], options: { readonly payload: typeof ChangeCharacterRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ChangeCharacter200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeCharacter400", ChangeCharacter400> | TaverneApiError<"ChangeCharacter404", ChangeCharacter404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ChangeCharacterPathParams.Encoded)["card"], options: { readonly payload: typeof ChangeCharacterRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ChangeCharacter200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ChangeCharacter400", ChangeCharacter400> | TaverneApiError<"ChangeCharacter404", ChangeCharacter404>, R>;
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
* persona's name, and the greeting keeps its macros, which resolve when it is
* shown.
*/
readonly "createChat": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof CreateChatPathParams.Encoded)["card"], options: { readonly payload: typeof CreateChatRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<CreateChat201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CreateChat400", CreateChat400> | TaverneApiError<"CreateChat404", CreateChat404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof CreateChatPathParams.Encoded)["card"], options: { readonly payload: typeof CreateChatRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<CreateChat201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"CreateChat400", CreateChat400> | TaverneApiError<"CreateChat404", CreateChat404>, R>;
  }
  /**
* One page of a chat, the newest messages when no page is named.
* 
* A long chat opens on its last page, and the client asks for the pages
* before it as the user scrolls up.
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
* Adds a message at the end of a chat.
*/
readonly "appendMessage": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof AppendMessagePathParams.Encoded)["card"], chat: (typeof AppendMessagePathParams.Encoded)["chat"], options: { readonly payload: typeof AppendMessageRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<AppendMessage201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AppendMessage404", AppendMessage404> | TaverneApiError<"AppendMessage409", AppendMessage409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof AppendMessagePathParams.Encoded)["card"], chat: (typeof AppendMessagePathParams.Encoded)["chat"], options: { readonly payload: typeof AppendMessageRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<AppendMessage201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"AppendMessage404", AppendMessage404> | TaverneApiError<"AppendMessage409", AppendMessage409>, R>;
  }
  /**
* Replaces a message's text, and the text of the swipe it shows.
*/
readonly "editMessage": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof EditMessagePathParams.Encoded)["card"], chat: (typeof EditMessagePathParams.Encoded)["chat"], index: (typeof EditMessagePathParams.Encoded)["index"], options: { readonly payload: typeof EditMessageRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<EditMessage200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"EditMessage404", EditMessage404> | TaverneApiError<"EditMessage409", EditMessage409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof EditMessagePathParams.Encoded)["card"], chat: (typeof EditMessagePathParams.Encoded)["chat"], index: (typeof EditMessagePathParams.Encoded)["index"], options: { readonly payload: typeof EditMessageRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<EditMessage200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"EditMessage404", EditMessage404> | TaverneApiError<"EditMessage409", EditMessage409>, R>;
  }
  /**
* Deletes a message. The messages after it move up by one.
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
* Renames a chat.
*/
readonly "renameChat": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof RenameChatPathParams.Encoded)["card"], chat: (typeof RenameChatPathParams.Encoded)["chat"], options: { readonly payload: typeof RenameChatRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<RenameChat200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RenameChat400", RenameChat400> | TaverneApiError<"RenameChat404", RenameChat404> | TaverneApiError<"RenameChat409", RenameChat409>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof RenameChatPathParams.Encoded)["card"], chat: (typeof RenameChatPathParams.Encoded)["chat"], options: { readonly payload: typeof RenameChatRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<RenameChat200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"RenameChat400", RenameChat400> | TaverneApiError<"RenameChat404", RenameChat404> | TaverneApiError<"RenameChat409", RenameChat409>, R>;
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
* Asks for the character's reply and streams it.
* 
* The stream is `text/event-stream`. A `saved` event (`Saved`) comes first
* when the user's message went into the chat, then `text` and `reasoning`
* events (`Piece`) as the reply arrives, then one `done` event (`Done`) once
* the reply is in the chat. The user's message is saved before the model is
* asked; the reply when it ends, is stopped, fails, or loses its reader, so
* what arrived is kept whichever way it ends.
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
* events (`Piece`) as the reply arrives, then one `done` event (`Done`) once
* the reply is in the chat. The user's message is saved before the model is
* asked; the reply when it ends, is stopped, fails, or loses its reader, so
* what arrived is kept whichever way it ends.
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
* `<character> - <date> imported`, and a message the file names no
* speaker for goes under the card's name or the user's.
*/
readonly "importChat": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ImportChatPathParams.Encoded)["card"], options: { readonly payload: typeof ImportChatRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<ImportChat201, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ImportChat400", ImportChat400> | TaverneApiError<"ImportChat404", ImportChat404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ImportChatPathParams.Encoded)["card"], options: { readonly payload: typeof ImportChatRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<ImportChat201, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ImportChat400", ImportChat400> | TaverneApiError<"ImportChat404", ImportChat404>, R>;
  }
  /**
* A character's picture in full size, the PNG with its card in it.
*/
readonly "readPicture": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadPicturePathParams.Encoded)["card"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadPicture404", ReadPicture404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadPicturePathParams.Encoded)["card"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadPicture404", ReadPicture404>, R>;
  }
  /**
* A character's picture in full size, the PNG with its card in it.
*/
readonly "readPictureStream": (card: (typeof ReadPicturePathParams.Encoded)["card"]) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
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
* A character's picture as a small thumbnail, cropped to 96 by 144.
* 
* The thumbnail is kept where SillyTavern keeps its own, and made again once
* the card changes after it. It is a JPEG, or a PNG when SillyTavern made it
* with its `thumbnails.format` set to `png`.
*/
readonly "readThumbnail": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadThumbnailPathParams.Encoded)["card"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadThumbnail404", ReadThumbnail404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof ReadThumbnailPathParams.Encoded)["card"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadThumbnail404", ReadThumbnail404>, R>;
  }
  /**
* A character's picture as a small thumbnail, cropped to 96 by 144.
* 
* The thumbnail is kept where SillyTavern keeps its own, and made again once
* the card changes after it. It is a JPEG, or a PNG when SillyTavern made it
* with its `thumbnails.format` set to `png`.
*/
readonly "readThumbnailStream": (card: (typeof ReadThumbnailPathParams.Encoded)["card"]) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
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
* `<character>'s Lorebook`, and replaces a lorebook of that name.
*/
readonly "saveCharacterWorld": {
    <Config extends OperationConfig | undefined = undefined>(card: (typeof SaveCharacterWorldPathParams.Encoded)["card"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<SaveCharacterWorld200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SaveCharacterWorld400", SaveCharacterWorld400> | TaverneApiError<"SaveCharacterWorld404", SaveCharacterWorld404>, R>;
    <Config extends OperationConfig | undefined = undefined>(card: (typeof SaveCharacterWorldPathParams.Encoded)["card"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<SaveCharacterWorld200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SaveCharacterWorld400", SaveCharacterWorld400> | TaverneApiError<"SaveCharacterWorld404", SaveCharacterWorld404>, R>;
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
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params: typeof SearchChatsParams.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<SearchChats200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly params: typeof SearchChatsParams.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<SearchChats200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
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
* Whether there is an OpenRouter key, and where it comes from.
*/
readonly "showKey": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ShowKey200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ShowKey200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* Sets the OpenRouter key.
* 
* The key goes into SillyTavern's `secrets.json` as its active OpenRouter
* key, so SillyTavern uses it too, and no answer carries it back. An
* `OPENROUTER_API_KEY` in the server's environment still overrides it.
*/
readonly "setKey": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof SetKeyRequestJson.Encoded; readonly config: Config }): Effect.Effect<WithOptionalResponse<SetKey200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SetKey400", SetKey400>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly payload: typeof SetKeyRequestJson.Encoded; readonly config?: Config | undefined }): Effect.Effect<WithOptionalResponse<SetKey200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"SetKey400", SetKey400>, R>;
  }
  /**
* Takes the active OpenRouter key out of `secrets.json`.
* 
* As in SillyTavern, the next key it keeps for OpenRouter becomes active, so
* the answer says which key is in use now, if any.
*/
readonly "clearKey": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ClearKey200, Config>, E | HttpClientError.HttpClientError | SchemaError, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ClearKey200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError, R>;
  }
  /**
* The models OpenRouter offers, in the order it lists them.
* 
* The list comes from the provider on every request, because it changes
* without taverne being told. A provider that fails or turns the request down
* answers [`crate::api::error::Code::Upstream`], and a server with no API key,
* set through `PUT /api/keys/openrouter` or in its environment, answers
* [`crate::api::error::Code::Internal`] saying where to set one.
*/
readonly "listModels": {
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<ListModels200, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListModels502", ListModels502>, R>;
    <Config extends OperationConfig | undefined = undefined>(options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<ListModels200, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ListModels502", ListModels502>, R>;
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
    <Config extends OperationConfig | undefined = undefined>(avatar: (typeof ReadPersonaPicturePathParams.Encoded)["avatar"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadPersonaPicture404", ReadPersonaPicture404>, R>;
    <Config extends OperationConfig | undefined = undefined>(avatar: (typeof ReadPersonaPicturePathParams.Encoded)["avatar"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadPersonaPicture404", ReadPersonaPicture404>, R>;
  }
  /**
* A persona's picture in full size.
*/
readonly "readPersonaPictureStream": (avatar: (typeof ReadPersonaPicturePathParams.Encoded)["avatar"]) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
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
    <Config extends OperationConfig | undefined = undefined>(avatar: (typeof ReadPersonaThumbnailPathParams.Encoded)["avatar"], options: { readonly config: Config }): Effect.Effect<WithOptionalResponse<Uint8Array, Config>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadPersonaThumbnail404", ReadPersonaThumbnail404>, R>;
    <Config extends OperationConfig | undefined = undefined>(avatar: (typeof ReadPersonaThumbnailPathParams.Encoded)["avatar"], options: { readonly config?: Config | undefined } | undefined): Effect.Effect<WithOptionalResponse<Uint8Array, Config | undefined>, E | HttpClientError.HttpClientError | SchemaError | TaverneApiError<"ReadPersonaThumbnail404", ReadPersonaThumbnail404>, R>;
  }
  /**
* A persona's picture as a small thumbnail, cropped to 96 by 144.
* 
* The thumbnail is kept where SillyTavern keeps its own, and made again once
* the picture changes after it.
*/
readonly "readPersonaThumbnailStream": (avatar: (typeof ReadPersonaThumbnailPathParams.Encoded)["avatar"]) => Stream.Stream<Uint8Array, E | HttpClientError.HttpClientError, R>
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
* Deletes a file. A message that names it goes without.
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

