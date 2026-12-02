import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Models_Shown } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { SettingsTag } from "../../tags.ts";

/** The models the connected provider offers with the key in use. */
export class ListModels extends Query.Service<ListModels>()("queries/ListModels", {
  success: Schema.Array(Models_Shown),
  error: Schema.String,
  staleTime: "10 minutes",
  tags: [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () =>
        taverne.listModels(undefined).pipe(
          Effect.map(({ models }) => models),
          withReason,
        );
    }),
  );
}
