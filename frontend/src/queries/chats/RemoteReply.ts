import { Query } from "@effect/ui";
import { Effect, Schema, Stream } from "effect";
import { Changes } from "../../api/Changes.ts";
import type { Change } from "../../api/generated.ts";
import { Owner } from "./Owner.ts";

/** A reply arriving in a chat that another device or tab asked for. */
export const Arriving = Schema.Struct({
  speaker: Schema.String,
  text: Schema.String,
  reasoning: Schema.String,
});
export type Arriving = typeof Arriving.Type;

const of = (owner: Owner, chat: string) => (change: Change) =>
  change.kind === "resync" ||
  ("chat" in change &&
    change.chat === chat &&
    (change.card ?? null) === ("card" in owner ? owner.card : null));

/**
 * Applies a change to what is arriving: a new piece shows, and the reply
 * goes as soon as it ends. The page that asked for it reads its own reply
 * back then, and would otherwise show it twice. After `resync` the feed may
 * have missed the end, so the reply goes until its next piece comes.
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
    case "chat":
    case "resync":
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
  args: { owner: Owner, chat: Schema.String },
  success: Schema.NullOr(Arriving),
  idleTimeToLive: "5 seconds",
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const changes = yield* Changes;
      return ({ owner, chat }) =>
        Stream.concat(
          Stream.make(null),
          changes.stream.pipe(Stream.filter(of(owner, chat)), Stream.switchMap(arrivingAfter)),
        );
    }),
  );
}
