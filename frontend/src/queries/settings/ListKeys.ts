import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Keys_Provider } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { SettingsTag } from "../tags.ts";

/** The OpenRouter keys taverne keeps, masked, or nothing when it keeps none. */
export class ListKeys extends Query.Service<ListKeys>()("queries/ListKeys", {
  success: Schema.NullOr(Keys_Provider),
  error: Schema.String,
  staleTime: "1 minute",
  tags: [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () =>
        taverne.listKeys(undefined).pipe(
          Effect.map(
            (providers) => providers.find(({ provider }) => provider === "openrouter") ?? null,
          ),
          withReason,
        );
    }),
  );
}
