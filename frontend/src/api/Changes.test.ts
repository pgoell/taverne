import { assert, describe, it } from "@effect/vitest";
import { Effect, Fiber, Stream } from "effect";
import { TestClock } from "effect/testing";
import { arrivingAfter } from "../queries/chats/RemoteReply.ts";
import { tagsOf } from "../queries/tags.ts";
import { follow } from "./Changes.ts";
import type { Change, TaverneApi } from "./generated.ts";

const world = (name: string): Change => ({ kind: "world", world: name });

describe("follow", () => {
  it.effect("connects again after a drop with the last id, reading everything once", () =>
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
      const fiber = yield* follow(events).pipe(Stream.take(4), Stream.runCollect, Effect.forkChild);
      yield* TestClock.adjust("4 seconds");
      const seen = yield* Fiber.join(fiber);
      assert.deepStrictEqual(seen, [world("A"), world("B"), { kind: "resync" }, world("C")]);
      assert.deepStrictEqual(asked, [undefined, "7"]);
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
      tagsOf({ kind: "resync" }).map((tag) => tag.name),
      ["chats", "characters", "worlds", "settings"],
    );
    assert.deepStrictEqual(tagsOf({ kind: "background" }), []);
  });
});

describe("arrivingAfter", () => {
  it.effect("shows a reply while it arrives and drops it once the chat is saved", () =>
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
    }),
  );
});
