import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { CharactersTag } from "../tags.ts";

/** A card's V2 `data`, every field it holds, as the editor changes it. */
export const CardData = Schema.Record(Schema.String, Schema.Json);
export type CardData = typeof CardData.Type;

/** One character's whole card, for the editor. */
export class ReadCard extends Query.Service<ReadCard>()("queries/ReadCard", {
  args: { card: Schema.String },
  success: CardData,
  error: Schema.String,
  staleTime: "30 seconds",
  tags: [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card }) =>
        taverne.readCharacter(card, undefined).pipe(
          Effect.map(({ card: shown }) =>
            typeof shown.data === "object" && shown.data !== null && !Array.isArray(shown.data)
              ? (shown.data as CardData)
              : {},
          ),
          withReason,
        );
    }),
  );
}
