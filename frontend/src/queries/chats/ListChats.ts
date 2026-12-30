import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Chats_Summary } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { timeOf } from "../../components/ago/ago.ts";
import { ChatsTag } from "../tags.ts";
import { byOwner, Owner } from "./Owner.ts";

/** Compares two chat summaries newest-first using parsed timestamps with string fallback. */
export const newestFirst = (a: Chats_Summary, b: Chats_Summary) => {
  const ta = timeOf(a.last_date);
  const tb = timeOf(b.last_date);
  if (!Number.isNaN(ta) && !Number.isNaN(tb) && tb !== ta) return tb - ta;
  if (!Number.isNaN(tb) && Number.isNaN(ta)) return 1;
  if (!Number.isNaN(ta) && Number.isNaN(tb)) return -1;
  return String(b.last_date).localeCompare(String(a.last_date));
};

/**
 * The chats of one character or group, the newest first. A group names a
 * chat before its first save writes the file; that one is left out until
 * then, as there is nothing in it to open.
 */
export class ListChats extends Query.Service<ListChats>()("queries/ListChats", {
  args: { owner: Owner },
  success: Schema.Array(Chats_Summary),
  error: Schema.String,
  staleTime: "2 minutes",
  tags: [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner }) =>
        byOwner<Effect.Effect<ReadonlyArray<Chats_Summary>, unknown>>(owner, {
          card: (card) => taverne.listChats(card, undefined),
          group: (group) =>
            taverne
              .listGroupChats(group, undefined)
              .pipe(
                Effect.map((chats) =>
                  chats.flatMap((chat) => (chat.summary ? [chat.summary] : [])),
                ),
              ),
        }).pipe(
          Effect.map((chats) => [...chats].sort(newestFirst)),
          withReason,
        );
    }),
  );
}
