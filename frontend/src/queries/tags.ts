import { Query } from "@effect/ui";
import { AsyncResult } from "effect/reactivity";
import type { Change } from "../api/generated.ts";

/** Every query that reads chats: a change to any chat refetches them. */
export const ChatsTag = Query.Tag("chats");

/** Every query that reads the connection, presets or personas: a settings change refetches them. */
export const SettingsTag = Query.Tag("settings");

/** Every query that reads character cards: a change to a card refetches them. */
export const CharactersTag = Query.Tag("characters");

/** Every query that reads lorebooks: a change to one refetches them. */
export const WorldsTag = Query.Tag("worlds");

/** Every query that reads the backgrounds: an upload, rename or delete refetches them. */
export const BackgroundsTag = Query.Tag("backgrounds");

/** Every query that reads quick reply sets: a change to one refetches them. */
export const QuickRepliesTag = Query.Tag("quick-replies");

/** The conversation with the assistant. */
export const AssistantTag = Query.Tag("assistant");

/** The tags of every query a change from the server can make stale. */
export const tagsOf = (change: Change): ReadonlyArray<Query.Tag> => {
  switch (change.kind) {
    case "chat":
    case "group":
      return [ChatsTag];
    case "character":
      return [CharactersTag, ChatsTag];
    case "world":
      return [WorldsTag];
    case "quick_reply_set":
      return [QuickRepliesTag];
    case "preset":
    case "persona":
    case "settings":
      return [SettingsTag];
    case "resync":
      return [
        ChatsTag,
        CharactersTag,
        WorldsTag,
        SettingsTag,
        BackgroundsTag,
        QuickRepliesTag,
        AssistantTag,
      ];
    case "background":
      return [BackgroundsTag];
    case "assistant":
      return [AssistantTag];
    case "replying":
    case "replied":
      return [];
  }
};

/** The last answer a query gave, or `undefined` while it has none. */
export const orUndefined = <A, E>(result: AsyncResult.AsyncResult<A, E>): A | undefined =>
  AsyncResult.getOrElse(result, () => undefined);
