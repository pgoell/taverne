import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Presets_Listed } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { SettingsTag } from "../../tags.ts";

/** The chat completion presets, and which one the next prompt is built from. */
export class ListPresets extends Query.Service<ListPresets>()("queries/ListPresets", {
  success: Presets_Listed,
  error: Schema.String,
  staleTime: "5 minutes",
  tags: [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.listPresets(undefined));
    }),
  );
}
