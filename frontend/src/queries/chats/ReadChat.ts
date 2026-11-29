import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { ChatPage } from "../../pages/chat/messages/Message.ts";
import { ChatsTag } from "../tags.ts";

/**
 * The last messages of one chat, with the revision to change it at: 200 of
 * them, or `limit` for a reader that has to reach further back. The page
 * always ends at the chat's end, so the newest message is always on it.
 */
export class ReadChat extends Query.Service<ReadChat>()("queries/ReadChat", {
  args: { card: Schema.String, chat: Schema.String, limit: Schema.optional(Schema.Number) },
  success: ChatPage,
  error: Schema.String,
  staleTime: "5 seconds",
  tags: [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, limit }) =>
        taverne
          .readChat(card, chat, { params: { limit: limit ?? 200 } })
          .pipe(Effect.flatMap(Schema.decodeUnknownEffect(ChatPage)), withReason);
    }),
  );
}
