import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Text_Shown } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { SettingsTag } from "../../tags.ts";

/** The text completion server replies can come from, and the templates its prompt is built from. */
export class ReadTextConnection extends Query.Service<ReadTextConnection>()(
  "queries/ReadTextConnection",
  {
    success: Text_Shown,
    error: Schema.String,
    staleTime: "1 minute",
    tags: [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => taverne.readTextConnection(undefined).pipe(withReason);
    }),
  );
}
