import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Translate_Keys, Translate_Settings } from "../../../../api/generated.ts";
import { Taverne, withReason } from "../../../../api/Taverne.ts";
import { SettingsTag } from "../../../../queries/tags.ts";

/**
 * The translation settings, each at SillyTavern's default where
 * `settings.json` holds none.
 */
export class ReadTranslateSettings extends Query.Service<ReadTranslateSettings>()(
  "queries/ReadTranslateSettings",
  {
    success: Translate_Settings,
    error: Schema.String,
    staleTime: "1 minute",
    tags: [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.showTranslateSettings(undefined));
    }),
  );
}

/**
 * Whether the DeepL and LibreTranslate keys are set, each masked, and which
 * LibreTranslate server is used.
 */
export class ReadTranslateKeys extends Query.Service<ReadTranslateKeys>()(
  "queries/ReadTranslateKeys",
  {
    success: Translate_Keys,
    error: Schema.String,
    staleTime: "1 minute",
    tags: [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.showTranslateKeys(undefined));
    }),
  );
}
