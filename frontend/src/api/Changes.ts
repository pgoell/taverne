import { Context, Effect, Layer, PubSub, Ref, Stream } from "effect";
import type { Change, TaverneApi } from "./generated.ts";
import { Taverne } from "./Taverne.ts";

const resync: Change = { kind: "resync" };

/** How long a dropped feed waits before it connects again. */
const RECONNECT = "4 seconds";

/**
 * Every change the server reports, for as long as the stream runs. A feed
 * that drops waits, then connects again with the last change it was sent,
 * so the server sends what it missed, or `resync` when it no longer can.
 * A feed that was sent no numbered change yet has nothing to name, so it
 * sends `resync` itself before it connects again; while the server cannot
 * be reached, that comes once per attempt, as a slow poll.
 */
export const follow = (events: TaverneApi["eventsSse"]): Stream.Stream<Change> =>
  Stream.unwrap(
    Effect.map(Ref.make<string | undefined>(undefined), (last) => {
      const connect = Stream.unwrap(
        Effect.map(Ref.get(last), (id) =>
          events(id === undefined ? undefined : { params: { "Last-Event-ID": id } }).pipe(
            Stream.tap((event) => (event.id === undefined ? Effect.void : Ref.set(last, event.id))),
            Stream.map((event) => event.data),
          ),
        ),
      );
      const dropped = Stream.unwrap(
        Effect.andThen(Effect.sleep(RECONNECT), Ref.get(last)).pipe(
          Effect.map((id) => (id === undefined ? Stream.make(resync) : Stream.empty)),
        ),
      );
      return Stream.concat(connect.pipe(Stream.catchCause(() => Stream.empty)), dropped).pipe(
        Stream.forever,
      );
    }),
  );

/**
 * The server's change feed, read over one connection however many parts of
 * the page follow it. The root provides it, and every component that names
 * this layer below it shares that connection.
 */
export class Changes extends Context.Service<Changes, { readonly stream: Stream.Stream<Change> }>()(
  "taverne/api/Changes",
) {
  static readonly layer = Layer.effect(
    Changes,
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      const hub = yield* PubSub.sliding<Change>(256);
      yield* follow(taverne.eventsSse).pipe(
        Stream.runForEach((change) => PubSub.publish(hub, change)),
        Effect.forkScoped,
      );
      return { stream: Stream.fromPubSub(hub) };
    }),
  ).pipe(Layer.provide(Taverne.layer()));
}
