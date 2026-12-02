import { assert, describe, it } from "@effect/vitest";
import { Effect, Fiber, Queue, Stream } from "effect";
import { TestClock } from "effect/testing";
import { arrivingAfter } from "../queries/chats/RemoteReply.ts";
import { tagsOf } from "../queries/tags.ts";
import { follow } from "./Changes.ts";
import type { Change, TaverneApi } from "./generated.ts";

const world = (name: string): Change => ({ kind: "world", world: name });

const settle = Effect.repeat(Effect.yieldNow, { times: 20 });

describe("follow", () => {
  it.effect("connects again after a drop with the last id, for the server to replay", () =>
    Effect.gen(function* () {
      const asked: Array<string | undefined> = [];
      const events: TaverneApi["eventsSse"] = (options) => {
        asked.push(options?.params?.["Last-Event-ID"] ?? undefined);
        return asked.length === 1
          ? Stream.make(
              { event: "message", id: "7", data: world("A") },
              { event: "message", id: undefined, data: world("B") },
            ).pipe(Stream.concat(Stream.die("dropped")))
          : Stream.make({ event: "message", id: "8", data: world("C") });
      };
      const fiber = yield* follow(events, Effect.never).pipe(
        Stream.take(3),
        Stream.runCollect,
        Effect.forkChild,
      );
      yield* settle;
      yield* TestClock.adjust("4 seconds");
      const seen = yield* Fiber.join(fiber);
      assert.deepStrictEqual(seen, [world("A"), world("B"), world("C")]);
      assert.deepStrictEqual(asked, [undefined, "7"]);
    }),
  );
});

describe("follow on return", () => {
  it.effect("connects again at once when the page is shown, naming the last id", () =>
    Effect.gen(function* () {
      const shown = yield* Queue.unbounded<void>();
      const asked: Array<string | undefined> = [];
      const events: TaverneApi["eventsSse"] = (options) => {
        asked.push(options?.params?.["Last-Event-ID"] ?? undefined);
        return asked.length === 1
          ? Stream.make({ event: "message", id: "7", data: world("A") }).pipe(
              Stream.concat(Stream.never),
            )
          : Stream.make({ event: "message", id: "8", data: world("B") });
      };
      const fiber = yield* follow(events, Queue.take(shown)).pipe(
        Stream.take(2),
        Stream.runCollect,
        Effect.forkChild,
      );
      yield* Effect.yieldNow;
      yield* Queue.offer(shown, undefined);
      const seen = yield* Fiber.join(fiber);
      assert.deepStrictEqual(seen, [world("A"), world("B")]);
      assert.deepStrictEqual(asked, [undefined, "7"]);
    }),
  );
});

describe("follow without an id", () => {
  it.effect("reads everything again after a drop when it has no id to name", () =>
    Effect.gen(function* () {
      let calls = 0;
      const events: TaverneApi["eventsSse"] = () => {
        calls += 1;
        return calls === 1
          ? Stream.die("dropped")
          : Stream.make({ event: "message", id: "9", data: world("D") });
      };
      const fiber = yield* follow(events, Effect.never).pipe(
        Stream.take(2),
        Stream.runCollect,
        Effect.forkChild,
      );
      yield* settle;
      yield* TestClock.adjust("4 seconds");
      assert.deepStrictEqual(yield* Fiber.join(fiber), [{ kind: "resync" }, world("D")]);
    }),
  );
});

describe("tagsOf", () => {
  it("refetches what each change makes stale", () => {
    assert.deepStrictEqual(
      tagsOf({ kind: "chat", card: "Ada", chat: "c", revision: "r" }).map((tag) => tag.name),
      ["chats"],
    );
    assert.deepStrictEqual(
      tagsOf({ kind: "quick_reply_set", set: "Default" }).map((tag) => tag.name),
      ["quick-replies"],
    );
    assert.deepStrictEqual(
      tagsOf({ kind: "resync" }).map((tag) => tag.name),
      ["chats", "characters", "worlds", "settings", "backgrounds", "quick-replies", "assistant"],
    );
    assert.deepStrictEqual(
      tagsOf({ kind: "assistant" }).map((tag) => tag.name),
      ["assistant"],
    );
    assert.deepStrictEqual(
      tagsOf({ kind: "background" }).map((tag) => tag.name),
      ["backgrounds"],
    );
  });
});

describe("arrivingAfter", () => {
  it.effect("shows a reply while it arrives and drops it as soon as it ends", () =>
    Effect.gen(function* () {
      const piece = yield* Stream.runCollect(
        arrivingAfter({
          kind: "replying",
          card: "Ada",
          chat: "c",
          speaker: "Ada",
          text: "Hel",
          reasoning: "",
        }),
      );
      assert.deepStrictEqual(piece, [{ speaker: "Ada", text: "Hel", reasoning: "" }]);
      const saved = yield* Stream.runCollect(
        arrivingAfter({ kind: "chat", card: "Ada", chat: "c", revision: "r" }),
      );
      assert.deepStrictEqual(saved, [null]);
      const ended = yield* Stream.runCollect(
        arrivingAfter({ kind: "replied", card: "Ada", chat: "c" }),
      );
      assert.deepStrictEqual(ended, [null]);
      const missed = yield* Stream.runCollect(arrivingAfter({ kind: "resync" }));
      assert.deepStrictEqual(missed, [null]);
    }),
  );
});
