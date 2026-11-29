import { Query } from "@effect/ui";
import { Effect, Schema, Stream } from "effect";
import { Changes } from "../../api/Changes.ts";
import type { Change } from "../../api/generated.ts";

/** A reply arriving in a chat that another device or tab asked for. */
export const Arriving = Schema.Struct({
  speaker: Schema.String,
  text: Schema.String,
  reasoning: Schema.String,
});
export type Arriving = typeof Arriving.Type;

/** How long a reply that ended stays on screen when no saved chat follows it. */
const LINGER = "1500 millis";

const of = (card: string, chat: string) => (change: Change) =>
  "chat" in change && change.chat === chat && (change.card ?? null) === card;

/**
 * Applies a change to what is arriving: a new piece shows, and the reply
 * goes once the chat it went into is saved, or soon after it ended without
 * one, as a stopped reply that brought nothing ends.
 */
export const arrivingAfter = (change: Change): Stream.Stream<Arriving | null> => {
  switch (change.kind) {
    case "replying":
      return Stream.make({
        speaker: change.speaker,
        text: change.text,
        reasoning: change.reasoning,
      });
    case "replied":
      return Stream.fromEffect(Effect.as(Effect.sleep(LINGER), null));
    case "chat":
      return Stream.make(null);
    default:
      return Stream.empty;
  }
};

/**
 * The reply arriving in one chat from elsewhere, or null while none is. A
 * reply this page asked for itself arrives here too, so the page shows this
 * only while it streams none of its own.
 */
export class RemoteReply extends Query.StreamService<RemoteReply>()("queries/RemoteReply", {
  args: { card: Schema.String, chat: Schema.String },
  success: Schema.NullOr(Arriving),
  idleTimeToLive: "5 seconds",
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const changes = yield* Changes;
      return ({ card, chat }) =>
        Stream.concat(
          Stream.make(null),
          changes.stream.pipe(Stream.filter(of(card, chat)), Stream.switchMap(arrivingAfter)),
        );
    }),
  );
}
