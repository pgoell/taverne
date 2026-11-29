import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Characters_Entry } from "../api/generated.ts";
import { reasonOf, Taverne } from "../api/Taverne.ts";

/** Every character, as the index lists them, most recently changed first. */
export class ListCharacters extends Query.Service<ListCharacters>()("queries/ListCharacters", {
  success: Schema.Array(Characters_Entry),
  error: Schema.String,
  staleTime: "30 seconds",
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () =>
        taverne
          .listCharacters({ params: { limit: 1000, sort: "modified", direction: "desc" } })
          .pipe(
            Effect.map((listed) => listed.characters),
            Effect.mapError(reasonOf),
          );
    }),
  );
}
