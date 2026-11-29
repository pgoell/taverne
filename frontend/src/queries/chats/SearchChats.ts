import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Chats_Found } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { ChatsTag } from "../tags.ts";

/** The chat messages, of every character and group, whose text holds `q`. */
export class SearchChats extends Query.Service<SearchChats>()("queries/SearchChats", {
  args: { q: Schema.String },
  success: Schema.Array(Chats_Found),
  error: Schema.String,
  staleTime: "30 seconds",
  tags: [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ q }) => taverne.searchChats({ params: { q, limit: 50 } }).pipe(withReason);
    }),
  );
}
