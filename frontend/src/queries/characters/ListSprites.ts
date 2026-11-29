import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Expressions_Sprite } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { CharactersTag } from "../tags.ts";

/** One sprite file of a character: what it is shown for, and which file it is. */
export const Sprite = Expressions_Sprite;
export type Sprite = typeof Expressions_Sprite.Type;

/**
 * Where a sprite's picture is read. The version it carries is the one the
 * list answered with, so a replaced sprite is never shown from the cache.
 */
export const spriteUrl = (card: string, sprite: Sprite): string =>
  `/api/characters/${encodeURIComponent(card)}/sprites/${encodeURIComponent(sprite.name)}?v=${sprite.version}`;

/** The sprites a character has, its alternates of one expression among them. */
export class ListSprites extends Query.Service<ListSprites>()("queries/ListSprites", {
  args: { card: Schema.String },
  success: Schema.Array(Sprite),
  error: Schema.String,
  staleTime: "30 seconds",
  tags: [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card }) => withReason(taverne.listSprites(card, undefined));
    }),
  );
}
