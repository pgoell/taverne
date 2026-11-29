import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Chats_RecentChat } from "../api/generated.ts";
import { reasonOf, Taverne } from "../api/Taverne.ts";

/** The chats of every character, the one with the newest message first. */
export class RecentChats extends Query.Service<RecentChats>()("queries/RecentChats", {
  success: Schema.Array(Chats_RecentChat),
  error: Schema.String,
  staleTime: "10 seconds",
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => taverne.recentChats({ params: { limit: 50 } }).pipe(Effect.mapError(reasonOf));
    }),
  );
}
