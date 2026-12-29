import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Data_bank_Listed, Vectors_Settings } from "../../../../api/generated.ts";
import { Taverne, withReason } from "../../../../api/Taverne.ts";
import { SettingsTag } from "../../../../queries/tags.ts";

/** Vector storage settings, each at SillyTavern's default when unset. */
export class ReadVectorSettings extends Query.Service<ReadVectorSettings>()(
  "queries/ReadVectorSettings",
  {
    success: Vectors_Settings,
    error: Schema.String,
    staleTime: "1 minute",
    tags: [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.showVectorSettings(undefined));
    }),
  );
}

/** Global files shelved in the Data Bank. */
export class ListGlobalDataBank extends Query.Service<ListGlobalDataBank>()(
  "queries/ListGlobalDataBank",
  {
    success: Schema.Array(Data_bank_Listed),
    error: Schema.String,
    staleTime: "1 minute",
    tags: [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.listGlobalDataBank(undefined));
    }),
  );
}
