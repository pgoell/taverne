import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { ChatPage } from "../../pages/chat/messages/Message.ts";
import { ChatsTag } from "../tags.ts";
import { byOwner, Owner } from "./Owner.ts";

/**
 * The last messages of one chat, with the revision to change it at: 200 of
 * them, or `limit` for a reader that has to reach further back. The page
 * always ends at the chat's end, so the newest message is always on it.
 */
export class ReadChat extends Query.Service<ReadChat>()("queries/ReadChat", {
  args: { owner: Owner, chat: Schema.String, limit: Schema.optional(Schema.Number) },
  success: ChatPage,
  error: Schema.String,
  staleTime: "5 seconds",
  tags: [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, limit }) => {
        const page = { params: { limit: limit ?? 200 } };
        return byOwner<Effect.Effect<unknown, unknown>>(owner, {
          card: (card) => taverne.readChat(card, chat, page),
          group: (group) => taverne.readGroupChat(group, chat, page),
        }).pipe(Effect.flatMap(Schema.decodeUnknownEffect(ChatPage)), withReason);
      };
    }),
  );
}
