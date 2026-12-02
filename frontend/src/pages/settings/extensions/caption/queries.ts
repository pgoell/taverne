import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Caption_Settings } from "../../../../api/generated.ts";
import { Taverne, withReason } from "../../../../api/Taverne.ts";
import { SettingsTag } from "../../../../queries/tags.ts";

/**
 * The captioning settings, each at SillyTavern's default where
 * `settings.json` holds none.
 */
export class ReadCaptionSettings extends Query.Service<ReadCaptionSettings>()(
  "queries/ReadCaptionSettings",
  {
    success: Caption_Settings,
    error: Schema.String,
    staleTime: "1 minute",
    tags: [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.showCaptionSettings(undefined));
    }),
  );
}
