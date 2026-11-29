import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Chats_Summary } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { ChatsTag } from "../tags.ts";

/** One character's chats, the newest first. */
export class ListChats extends Query.Service<ListChats>()("queries/ListChats", {
  args: { card: Schema.String },
  success: Schema.Array(Chats_Summary),
  error: Schema.String,
  staleTime: "10 seconds",
  refetchInterval: "15 seconds",
  tags: [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card }) =>
        taverne.listChats(card, undefined).pipe(
          Effect.map((chats) =>
            [...chats].sort((a, b) => String(b.last_date).localeCompare(String(a.last_date))),
          ),
          withReason,
        );
    }),
  );
}
