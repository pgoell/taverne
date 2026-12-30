import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { CharactersTag } from "../tags.ts";

/** What the chat shows of a character's card. */
export const Character = Schema.Struct({
  name: Schema.String,
  /** The name the character goes by in the chat, which `{{char}}` becomes. */
  chatName: Schema.String,
  description: Schema.String,
  creator_notes: Schema.String,
  tags: Schema.Array(Schema.String),
  fav: Schema.Boolean,
  world: Schema.String,
  greetings: Schema.optional(Schema.Array(Schema.String)),
});
export type Character = typeof Character.Type;

const text = (value: unknown): string => (typeof value === "string" ? value : "");

const greetingsOf = (data: Record<string, unknown>): ReadonlyArray<string> => {
  const first = text(data.first_mes);
  const alternates = Array.isArray(data.alternate_greetings)
    ? data.alternate_greetings.filter((item): item is string => typeof item === "string")
    : [];
  if (alternates.length === 0) return first === "" ? [] : [first];
  return first === "" ? alternates : [first, ...alternates];
};

/** One character's card, read from its PNG. */
export class ReadCharacter extends Query.Service<ReadCharacter>()("queries/ReadCharacter", {
  args: { card: Schema.String },
  success: Character,
  error: Schema.String,
  staleTime: "5 minutes",
  tags: [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card }) =>
        taverne.readCharacter(card, undefined).pipe(
          Effect.map(({ card: shown, stem }) => {
            const data = (shown.data ?? {}) as Record<string, unknown>;
            const extensions = (data.extensions ?? {}) as Record<string, unknown>;
            const name = text(data.name) || stem;
            return {
              name,
              chatName: text(data.nickname).trim() || name,
              description: text(data.description),
              creator_notes: text(data.creator_notes),
              tags: Array.isArray(data.tags)
                ? data.tags.filter((tag) => typeof tag === "string")
                : [],
              fav: extensions.fav === true || shown.fav === true,
              world: text(extensions.world),
              greetings: greetingsOf(data),
            };
          }),
          withReason,
        );
    }),
  );
}
