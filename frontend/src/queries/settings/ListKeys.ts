import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Keys_Provider } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { SettingsTag } from "../tags.ts";

/** Every provider taverne knows, with the keys it keeps for each, masked. */
export class ListKeys extends Query.Service<ListKeys>()("queries/ListKeys", {
  success: Schema.Array(Keys_Provider),
  error: Schema.String,
  staleTime: "1 minute",
  tags: [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.listKeys(undefined));
    }),
  );
}

/** The OpenRouter entry of a key list, the provider every reply goes to. */
export const openRouterOf = (
  providers: ReadonlyArray<Keys_Provider> | undefined,
): Keys_Provider | null | undefined =>
  providers === undefined
    ? undefined
    : (providers.find(({ provider }) => provider === "openrouter") ?? null);
