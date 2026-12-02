import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Quick_replies_Picked } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { ChatsTag, QuickRepliesTag, SettingsTag } from "../../tags.ts";

/**
 * The sets one character adds to the ones every chat shows. The route reads
 * them from `settings.json`, so a settings change makes this stale.
 */
export class ReadCharacterQuickReplies extends Query.Service<ReadCharacterQuickReplies>()(
  "queries/ReadCharacterQuickReplies",
  {
    args: { card: Schema.String },
    success: Quick_replies_Picked,
    error: Schema.String,
    staleTime: "30 seconds",
    tags: [QuickRepliesTag, SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card }) => withReason(taverne.readCharacterQuickReplies(card, undefined));
    }),
  );
}

/**
 * The sets one chat adds to the ones its character and every chat show. The
 * route reads them from the chat's own `chat_metadata`, so a chat change makes
 * this stale.
 */
export class ReadChatQuickReplies extends Query.Service<ReadChatQuickReplies>()(
  "queries/ReadChatQuickReplies",
  {
    args: { card: Schema.String, chat: Schema.String },
    success: Quick_replies_Picked,
    error: Schema.String,
    staleTime: "30 seconds",
    tags: [QuickRepliesTag, ChatsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat }) => withReason(taverne.readChatQuickReplies(card, chat, undefined));
    }),
  );
}
