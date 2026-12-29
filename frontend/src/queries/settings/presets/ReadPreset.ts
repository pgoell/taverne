import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { SettingsTag } from "../../tags.ts";

/** A chat completion preset, every key of its file, so a change can send it back whole. */
export const Preset = Schema.Record(Schema.String, Schema.Json);
export type Preset = typeof Preset.Type;

/** One chat completion preset by its name. */
export class ReadPreset extends Query.Service<ReadPreset>()("queries/ReadPreset", {
  args: { name: Schema.String },
  success: Preset,
  error: Schema.String,
  staleTime: "5 minutes",
  tags: [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ name }) => withReason(taverne.readPreset(name, undefined));
    }),
  );
}
