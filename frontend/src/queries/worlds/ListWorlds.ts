import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Worlds_Listed } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { SettingsTag, WorldsTag } from "../tags.ts";

/** Every lorebook, and the ones every chat draws on. */
export class ListWorlds extends Query.Service<ListWorlds>()("queries/ListWorlds", {
  success: Worlds_Listed,
  error: Schema.String,
  staleTime: "5 minutes",
  tags: [WorldsTag, SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.listWorlds(undefined));
    }),
  );
}
