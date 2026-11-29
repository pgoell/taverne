import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Reply_Prompt } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { CharactersTag, ChatsTag, SettingsTag, WorldsTag } from "../tags.ts";
import { byOwner, Owner } from "./Owner.ts";

/**
 * The prompt the next reply would be asked with, built without asking the
 * model. In a group it is the prompt of the member who would answer next.
 */
export class ReadPrompt extends Query.Service<ReadPrompt>()("queries/ReadPrompt", {
  args: { owner: Owner, chat: Schema.String, revision: Schema.String, text: Schema.String },
  success: Reply_Prompt,
  error: Schema.String,
  staleTime: "5 seconds",
  tags: [ChatsTag, CharactersTag, SettingsTag, WorldsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, revision, text }) => {
        const payload = { revision, kind: "send" as const, text };
        return withReason(
          byOwner<Effect.Effect<Reply_Prompt, unknown>>(owner, {
            card: (card) => taverne.replyPrompt(card, chat, { payload }),
            group: (group) => taverne.groupReplyPrompt(group, chat, { payload }),
          }),
        );
      };
    }),
  );
}
