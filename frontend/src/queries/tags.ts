import { Query } from "@effect/ui";

/** Every query that reads chats: a change to any chat refetches them. */
export const ChatsTag = Query.Tag("chats");
