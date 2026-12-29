import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Keys_Provider } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { SettingsTag } from "../../tags.ts";

/** Every provider taverne knows, with the keys it keeps for each, masked. */
export class ListKeys extends Query.Service<ListKeys>()("queries/ListKeys", {
  success: Schema.Array(Keys_Provider),
  error: Schema.String,
  staleTime: "5 minutes",
  tags: [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.listKeys(undefined));
    }),
  );
}

/** Whether the provider can be sent to: it has a key in use, or it is a server that needs none. */
export const reachable = (keys: ReadonlyArray<Keys_Provider>, provider: string): boolean =>
  provider === "custom" ||
  keys.some((entry) => entry.provider === provider && entry.origin != null);
