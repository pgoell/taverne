import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { BackgroundsTag } from "../tags.ts";

/** The file name of every background, sorted. */
export class ListBackgrounds extends Query.Service<ListBackgrounds>()("queries/ListBackgrounds", {
  success: Schema.Array(Schema.String),
  error: Schema.String,
  staleTime: "1 minute",
  tags: [BackgroundsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.listBackgrounds(undefined));
    }),
  );
}
