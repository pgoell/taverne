import { Query } from "@effect/ui";

/** Every query that reads chats: a change to any chat refetches them. */
export const ChatsTag = Query.Tag("chats");

/** Every query that reads the connection, presets or personas: a settings change refetches them. */
export const SettingsTag = Query.Tag("settings");

/** Every query that reads character cards: a change to a card refetches them. */
export const CharactersTag = Query.Tag("characters");

/** Every query that reads lorebooks: a change to one refetches them. */
export const WorldsTag = Query.Tag("worlds");
