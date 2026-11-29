import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Quick_replies_Listed } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { QuickRepliesTag } from "../../tags.ts";

/** Every quick reply set the `QuickReplies` folder holds, by name. */
export class ListQuickReplySets extends Query.Service<ListQuickReplySets>()(
  "queries/ListQuickReplySets",
  {
    success: Quick_replies_Listed,
    error: Schema.String,
    staleTime: "30 seconds",
    tags: [QuickRepliesTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.listQuickReplySets(undefined));
    }),
  );
}
