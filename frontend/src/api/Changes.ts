import { Context, Effect, Layer, PubSub, Ref, Stream } from "effect";
import type { Change, TaverneApi } from "./generated.ts";
import { Taverne } from "./Taverne.ts";

const resync: Change = { kind: "resync" };

/** How long a dropped feed waits before it connects again. */
const RECONNECT = "4 seconds";

/**
 * Resolves shortly after the page comes back into view. A phone that unlocks
 * fires `visibilitychange` before its network radio has always woken, so a
 * short settle lets the reconnected feed land cleanly instead of failing at
 * once.
 */
export const shownAgain: Effect.Effect<void> = Effect.callback<void>((resume) => {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const check = () => {
    if (timer !== undefined) {
      clearTimeout(timer);
      timer = undefined;
    }
    if (document.visibilityState === "visible") {
      timer = setTimeout(() => {
        timer = undefined;
        if (document.visibilityState === "visible") resume(Effect.void);
      }, 300);
    }
  };
  document.addEventListener("visibilitychange", check);
  return Effect.sync(() => {
    if (timer !== undefined) clearTimeout(timer);
    document.removeEventListener("visibilitychange", check);
  });
});

/**
 * Every change the server reports, for as long as the stream runs. A feed
 * that drops waits, then connects again with the last change it was sent,
 * so the server sends what it missed, or `resync` when it no longer can.
 * A feed that was sent no numbered change yet has nothing to name, so it
 * sends `resync` itself before it connects again; while the server cannot
 * be reached, that comes once per attempt, as a slow poll. Each time
 * `shown` resolves, the feed connects again at once, without the wait.
 */
export const follow = (
  events: TaverneApi["eventsSse"],
  shown: Effect.Effect<void>,
): Stream.Stream<Change> =>
  Stream.unwrap(
    Effect.gen(function* () {
      const last = yield* Ref.make<string | undefined>(undefined);
      const woke = yield* Ref.make(false);
      const connect = Stream.unwrap(
        Effect.map(Ref.get(last), (id) =>
          events(id === undefined ? undefined : { params: { "Last-Event-ID": id } }).pipe(
            Stream.tap((event) => (event.id === undefined ? Effect.void : Ref.set(last, event.id))),
            Stream.map((event) => event.data),
          ),
        ),
      );
      const live = connect.pipe(
        Stream.catchCause(() => Stream.empty),
        Stream.interruptWhen(Effect.andThen(shown, Ref.set(woke, true))),
      );
      const pause = Effect.flatMap(Ref.getAndSet(woke, false), (early) =>
        early ? Effect.void : Effect.raceFirst(Effect.sleep(RECONNECT), shown),
      );
      const dropped = Stream.unwrap(
        Effect.andThen(pause, Ref.get(last)).pipe(
          Effect.map((id) => (id === undefined ? Stream.make(resync) : Stream.empty)),
        ),
      );
      return Stream.concat(live, dropped).pipe(Stream.forever);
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
      yield* follow(taverne.eventsSse, shownAgain).pipe(
        Stream.runForEach((change) => PubSub.publish(hub, change)),
        Effect.forkScoped,
      );
      return { stream: Stream.fromPubSub(hub) };
    }),
  ).pipe(Layer.provide(Taverne.layer()));
}
