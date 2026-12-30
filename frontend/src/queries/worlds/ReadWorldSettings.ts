import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Worlds_Settings } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { SettingsTag, WorldsTag } from "../tags.ts";

/** Global World Info scan, budget, and ordering settings. */
export class ReadWorldSettings extends Query.Service<ReadWorldSettings>()(
  "queries/ReadWorldSettings",
  {
    success: Worlds_Settings,
    error: Schema.String,
    staleTime: "5 minutes",
    tags: [SettingsTag, WorldsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.readWorldSettings(undefined));
    }),
  );
}
