import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Reply_Prompt } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { CharactersTag, ChatsTag, SettingsTag, WorldsTag } from "../tags.ts";

/** The prompt the next reply would be asked with, built without asking the model. */
export class ReadPrompt extends Query.Service<ReadPrompt>()("queries/ReadPrompt", {
  args: { card: Schema.String, chat: Schema.String, revision: Schema.String, text: Schema.String },
  success: Reply_Prompt,
  error: Schema.String,
  staleTime: "5 seconds",
  tags: [ChatsTag, CharactersTag, SettingsTag, WorldsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, revision, text }) =>
        withReason(taverne.replyPrompt(card, chat, { payload: { revision, kind: "send", text } }));
    }),
  );
}
