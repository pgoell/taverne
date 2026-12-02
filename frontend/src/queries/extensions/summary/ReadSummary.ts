import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Summary_Shown } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { byOwner, Owner } from "../../chats/Owner.ts";
import { ChatsTag } from "../../tags.ts";

/** A chat's latest summary, the one its next reply is sent with, and the message it is kept on. */
export class ReadSummary extends Query.Service<ReadSummary>()("queries/ReadSummary", {
  args: { owner: Owner, chat: Schema.String },
  success: Summary_Shown,
  error: Schema.String,
  staleTime: "5 seconds",
  tags: [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat }) =>
        withReason(
          byOwner<Effect.Effect<Summary_Shown, unknown>>(owner, {
            card: (card) => taverne.showSummary(card, chat, undefined),
            group: (group) => taverne.showGroupSummary(group, chat, undefined),
          }),
        );
    }),
  );
}
