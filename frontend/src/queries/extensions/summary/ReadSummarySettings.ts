import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Summary_Settings } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { SettingsTag } from "../../tags.ts";

/** How and when chats are summarised, each setting at SillyTavern's default where none is saved. */
export class ReadSummarySettings extends Query.Service<ReadSummarySettings>()(
  "queries/ReadSummarySettings",
  {
    success: Summary_Settings,
    error: Schema.String,
    staleTime: "1 minute",
    tags: [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.showSummarySettings(undefined));
    }),
  );
}
