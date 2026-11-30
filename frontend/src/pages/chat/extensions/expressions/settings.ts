import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Expressions_Settings } from "../../../../api/generated.ts";
import { Taverne, withReason } from "../../../../api/Taverne.ts";
import { SettingsTag } from "../../../../queries/tags.ts";

/** What `extension_settings.expressions` holds, every key of it. */
export const ExpressionSettings = Expressions_Settings;
export type ExpressionSettings = typeof Expressions_Settings.Type;

/** `EXPRESSION_API.llm`: the one classifier taverne runs. */
export const LLM = 2;

/** `EXPRESSION_API.none`: no classification, which is where the setting starts. */
export const NONE = 99;

/** How a reply is classified, and which sprite is shown for the answer. */
export class ReadExpressionSettings extends Query.Service<ReadExpressionSettings>()(
  "queries/ReadExpressionSettings",
  {
    success: ExpressionSettings,
    error: Schema.String,
    staleTime: "30 seconds",
    tags: [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.showExpressionSettings(undefined));
    }),
  );
}
