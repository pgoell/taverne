import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Worlds_CharacterBooks } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { CharactersTag, SettingsTag, WorldsTag } from "../tags.ts";

/** Additional lorebooks (`charLore`) linked to one character. */
export class ListCharacterWorlds extends Query.Service<ListCharacterWorlds>()(
  "queries/ListCharacterWorlds",
  {
    args: { card: Schema.String },
    success: Worlds_CharacterBooks,
    error: Schema.String,
    staleTime: "5 minutes",
    tags: [CharactersTag, SettingsTag, WorldsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card }) => withReason(taverne.listCharacterWorlds(card, undefined));
    }),
  );
}
