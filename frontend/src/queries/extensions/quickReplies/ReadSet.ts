import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { QuickRepliesTag } from "../../tags.ts";
import { QuickReplySet, setOf } from "./Set.ts";

/**
 * One quick reply set, read into the typed model. The route answers the set
 * file as it stands, so this is where its JSON becomes a `QuickReplySet`.
 */
export class ReadQuickReplySet extends Query.Service<ReadQuickReplySet>()(
  "queries/ReadQuickReplySet",
  {
    args: { name: Schema.String },
    success: QuickReplySet,
    error: Schema.String,
    staleTime: "30 seconds",
    tags: [QuickRepliesTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ name }) =>
        withReason(taverne.readQuickReplySet(name, undefined)).pipe(
          Effect.map((fields) => setOf(fields, name)),
        );
    }),
  );
}
