import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Display_Overview } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { SettingsTag } from "../../tags.ts";

/** Global regex scripts and bundled-script allowlists for the Display settings tab. */
export class ReadRegexOverview extends Query.Service<ReadRegexOverview>()(
  "queries/ReadRegexOverview",
  {
    success: Display_Overview,
    error: Schema.String,
    staleTime: "5 minutes",
    tags: [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.readRegexOverview(undefined));
    }),
  );
}
