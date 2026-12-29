import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Display_Scripts } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { CharactersTag, SettingsTag } from "../../tags.ts";

/**
 * The regex scripts that change how a chat's messages are shown: the
 * settings', the preset's and, in a card's chat, the card's.
 */
export class ListDisplayScripts extends Query.Service<ListDisplayScripts>()(
  "queries/ListDisplayScripts",
  {
    args: { card: Schema.optional(Schema.String) },
    success: Display_Scripts,
    error: Schema.String,
    staleTime: "5 minutes",
    tags: [SettingsTag, CharactersTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card }) =>
        withReason(taverne.listDisplayScripts({ params: card === undefined ? {} : { card } }));
    }),
  );
}
