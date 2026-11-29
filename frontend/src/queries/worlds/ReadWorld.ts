import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { WorldsTag } from "../tags.ts";

/** One lorebook as its file holds it, every key, so it can be written back whole. */
export class ReadWorld extends Query.Service<ReadWorld>()("queries/ReadWorld", {
  args: { name: Schema.String },
  success: Schema.Record(Schema.String, Schema.Json),
  error: Schema.String,
  staleTime: "30 seconds",
  tags: [WorldsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ name }) => withReason(taverne.readWorld(name, undefined));
    }),
  );
}
