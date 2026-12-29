import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Personas_Listed } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { SettingsTag } from "../tags.ts";

/** The personas the user writes as, and which one a new chat starts with. */
export class ListPersonas extends Query.Service<ListPersonas>()("queries/ListPersonas", {
  success: Personas_Listed,
  error: Schema.String,
  staleTime: "5 minutes",
  tags: [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.listPersonas(undefined));
    }),
  );
}
