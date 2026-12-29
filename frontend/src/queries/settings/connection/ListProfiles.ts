import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Profiles_Listed } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { SettingsTag } from "../../tags.ts";

/** The connection profiles and which one was applied last. */
export class ListProfiles extends Query.Service<ListProfiles>()("queries/ListProfiles", {
  success: Profiles_Listed,
  error: Schema.String,
  staleTime: "5 minutes",
  tags: [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.listProfiles(undefined));
    }),
  );
}
