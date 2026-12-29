import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Connection_Shown } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { SettingsTag } from "../../tags.ts";

/** The provider replies come from, the model kept for it, and every provider on offer. */
export class ReadConnection extends Query.Service<ReadConnection>()("queries/ReadConnection", {
  success: Connection_Shown,
  error: Schema.String,
  staleTime: "5 minutes",
  tags: [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => taverne.readConnection(undefined).pipe(withReason);
    }),
  );
}
