import { Command } from "@effect/ui";
import { Effect, Predicate, Schema, Stream } from "effect";
import { explain, Taverne } from "../../../../api/Taverne.ts";
import { ChatsTag } from "../../../../queries/tags.ts";
import { noticedOf, QuickReplyBarMessage } from "./bar.ts";

/** What a press reports where a script has no chat with one character to run in. */
export const NEEDS_A_CARD = "A script runs in a chat with one character, not in a group chat.";

/**
 * Runs a quick reply's STscript in the chat it was pressed in and reports what
 * the run says, event by event.
 *
 * A run writes to the chat and to both variable stores, so it invalidates the
 * chat tag; what it shows the reader is the bar's own business and stays in
 * the bar's model.
 */
export class RunScript extends Command.Service<RunScript>()("chat/RunScript", {
  args: {
    card: Schema.NullOr(Schema.String),
    chat: Schema.NullOr(Schema.String),
    script: Schema.String,
  },
  success: QuickReplyBarMessage,
  stream: true,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, script }) =>
        card === null || chat === null
          ? Stream.make(QuickReplyBarMessage.Failed({ reason: NEEDS_A_CARD }))
          : taverne.runScriptSse(card, chat, { payload: { script } }).pipe(
              Stream.map(({ data }) => noticedOf(data)),
              Stream.filter(Predicate.isNotUndefined),
              Stream.catch((failure) =>
                Stream.fromEffect(
                  Effect.map(explain(failure), (reason) => QuickReplyBarMessage.Failed({ reason })),
                ),
              ),
            );
    }),
  );
}
