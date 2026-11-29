import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { ChatPage } from "../../pages/chat/messages/Message.ts";
import { ChatsTag } from "../tags.ts";

/** The last 200 messages of one chat, with the revision to change it at. */
export class ReadChat extends Query.Service<ReadChat>()("queries/ReadChat", {
  args: { card: Schema.String, chat: Schema.String },
  success: ChatPage,
  error: Schema.String,
  staleTime: "5 seconds",
  refetchInterval: "4 seconds",
  tags: [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat }) =>
        taverne
          .readChat(card, chat, { params: { limit: 200 } })
          .pipe(Effect.flatMap(Schema.decodeUnknownEffect(ChatPage)), withReason);
    }),
  );
}
