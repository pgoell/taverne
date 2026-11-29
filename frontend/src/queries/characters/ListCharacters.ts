import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Characters_Entry } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { CharactersTag } from "../tags.ts";

/** Every character, as the index lists them, most recently changed first. */
export class ListCharacters extends Query.Service<ListCharacters>()("queries/ListCharacters", {
  success: Schema.Array(Characters_Entry),
  error: Schema.String,
  staleTime: "30 seconds",
  refetchInterval: "30 seconds",
  tags: [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () =>
        taverne
          .listCharacters({ params: { limit: 1000, sort: "modified", direction: "desc" } })
          .pipe(
            Effect.map((listed) => listed.characters),
            withReason,
          );
    }),
  );
}
