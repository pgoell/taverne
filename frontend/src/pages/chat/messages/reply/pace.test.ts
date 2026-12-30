import { type Cause, Deferred, Duration, Effect, Fiber, Queue, Stream } from "effect";
import { TestClock } from "effect/testing";
import { describe, expect, it } from "vitest";
import { awaitReplyFlush, paceStream, takePacedChunk, triggerReplyFlush } from "./pace.ts";

type Event =
  | { readonly _tag: "Saved"; readonly revision: string }
  | { readonly _tag: "Text"; readonly text: string }
  | { readonly _tag: "Speaker"; readonly name: string }
  | { readonly _tag: "Done"; readonly error: string | null }
  | { readonly _tag: "Failed"; readonly reason: string };

const textOf = (event: Event) => (event._tag === "Text" ? event.text : undefined);
const makeText = (text: string): Event => ({ _tag: "Text", text });
const immediate = (event: Event) => event._tag === "Saved";
const flushOn = (event: Event) =>
  event._tag === "Failed" || (event._tag === "Done" && event.error !== null);

describe("takePacedChunk", () => {
  it("slices up to the visible character budget without splitting surrogate pairs", () => {
    const first = takePacedChunk("hi 😀 world", 4);
    expect(first).toEqual({ chunk: "hi 😀", rest: " world", spent: 4 });
    const second = takePacedChunk("😀abc", 1);
    expect(second).toEqual({ chunk: "😀", rest: "abc", spent: 1 });
  });

  it("emits complete HTML tags and style/svg blocks atomically at zero visible cost", () => {
    const styled = takePacedChunk("<style>.x { color: red; }</style><em>Hello</em>", 2);
    expect(styled).toEqual({
      chunk: "<style>.x { color: red; }</style><em>He",
      rest: "llo</em>",
      spent: 2,
    });
    const trailing = takePacedChunk("llo</em>", 3);
    expect(trailing).toEqual({ chunk: "llo</em>", rest: "", spent: 3 });
  });

  it("does not stall on literal less-than comparisons", () => {
    const taken = takePacedChunk("3 < 5 is true", 5);
    expect(taken).toEqual({ chunk: "3 < 5", rest: " is true", spent: 5 });
  });

  it("emits internal_states blocks immediately at zero visible-character cost", () => {
    const text = "Hi!<internal_states><details><summary>State</summary>- Bond +6</details>";
    const taken = takePacedChunk(text, 3);
    expect(taken).toEqual({ chunk: text, rest: "", spent: 3, instant: true });

    const followUp = takePacedChunk("\n- Quest: active</internal_states>Next", 2, true);
    expect(followUp).toEqual({
      chunk: "\n- Quest: active</internal_states>Ne",
      rest: "xt",
      spent: 2,
    });
  });

  it("emits trailing markdown tracker sections immediately once reached", () => {
    const text = "Done.\n---\n**BONDS**\n- Hana ↔ David | BOND: +6\n**QUESTS**\n- Check door";
    const taken = takePacedChunk(text, 5);
    expect(taken).toEqual({ chunk: text, rest: "", spent: 5 });

    const continued = takePacedChunk("\n- Another item", 1, false, text);
    expect(continued).toEqual({ chunk: "\n- Another item", rest: "", spent: 0 });
  });

  it("keeps pacing normal prose after a mid-story scene break and bold heading", () => {
    const sceneBreak = "A.\n---\n\n**Later that night**\nHana: Where are you going? Stay here.";
    const taken = takePacedChunk(sceneBreak, 12);
    expect(taken.instant).toBeUndefined();
    expect(taken.spent).toBe(12);
    expect(taken.rest.length).toBeGreaterThan(0);

    const proseAfterSections =
      "A.\n---\n**BONDS**\n- a\n\n**QUESTS**\n- b\n\nAnd then she walked away.";
    const afterProse = takePacedChunk(proseAfterSections, 10);
    expect(afterProse.instant).toBeUndefined();
    expect(afterProse.spent).toBe(10);
    expect(afterProse.rest.length).toBeGreaterThan(0);
  });

  it("resumes normal pacing when an already-closed instant block sits in emittedTail", () => {
    const afterClosed = takePacedChunk(
      "More prose goes on here.",
      3,
      false,
      "Hi.<internal_states>x</internal_states>",
    );
    expect(afterClosed).toEqual({ chunk: "Mor", rest: "e prose goes on here.", spent: 3 });

    const afterGfx = takePacedChunk(
      "Still paced.",
      4,
      false,
      "Hi.<!-- GFX_START -->x<!-- GFX_END -->",
    );
    expect(afterGfx).toEqual({ chunk: "Stil", rest: "l paced.", spent: 4 });

    const splitOpener = takePacedChunk("ates>x</internal_states>", 2, false, "Hi.<internal_st");
    expect(splitOpener).toEqual({ chunk: "ates>x</internal_states>", rest: "", spent: 0 });
  });

  it("enters instant mode when an ordinary tag sits right before an instant opener", () => {
    const closed = takePacedChunk("ab<br><internal_states>x</internal_states>more", 2);
    expect(closed).toEqual({
      chunk: "ab<br><internal_states>x</internal_states>",
      rest: "more",
      spent: 2,
    });

    const open = takePacedChunk("ab</p><internal_states>x", 2);
    expect(open).toEqual({
      chunk: "ab</p><internal_states>x",
      rest: "",
      spent: 2,
      instant: true,
    });

    const unclosedInTail = takePacedChunk(
      "x</internal_states>more",
      2,
      false,
      "ab<br><internal_states>",
    );
    expect(unclosedInTail).toEqual({
      chunk: "x</internal_states>mo",
      rest: "re",
      spent: 2,
    });
  });

  it("exits instant mode when a close tag is split across two chunks", () => {
    const first = takePacedChunk("<internal_states>x</internal_st", 2, false, "Hi.");
    expect(first).toEqual({
      chunk: "<internal_states>x</internal_st",
      rest: "",
      spent: 0,
      instant: true,
    });

    const second = takePacedChunk(
      "ates>\nMore prose goes on.",
      3,
      true,
      "Hi.<internal_states>x</internal_st",
    );
    expect(second).toEqual({
      chunk: "ates>\nMo",
      rest: "re prose goes on.",
      spent: 3,
    });

    const splitGfxClose = takePacedChunk(
      "END -->\nNext line.",
      3,
      true,
      "Hi.<!-- GFX_START -->x<!-- GFX_",
    );
    expect(splitGfxClose).toEqual({
      chunk: "END -->\nNe",
      rest: "xt line.",
      spent: 3,
    });
  });
});

describe("paceStream", () => {
  it("spreads a fast burst over time and keeps trailing Done in order", async () => {
    const result = await Effect.gen(function* () {
      const received: Array<Event> = [];
      const source = Stream.fromIterable<Event>([
        { _tag: "Saved", revision: "r1" },
        { _tag: "Text", text: "Hello wonderful world!" },
        { _tag: "Done", error: null },
      ]);
      const fiber = yield* paceStream(source, {
        textOf,
        makeText,
        immediate,
        flushOn,
        charsPerSecond: 100,
        tickMs: 50,
      }).pipe(
        Stream.runForEach((event) =>
          Effect.sync(() => {
            received.push(event);
          }),
        ),
        Effect.forkChild({ startImmediately: true }),
      );

      yield* TestClock.adjust(Duration.zero);
      expect(received[0]).toEqual({ _tag: "Saved", revision: "r1" });
      expect(received.some((e) => e._tag === "Done")).toBe(false);
      const initialText = received
        .filter((e) => e._tag === "Text")
        .map((e) => e.text)
        .join("");
      expect(initialText.length).toBeGreaterThan(0);
      expect(initialText.length).toBeLessThan("Hello wonderful world!".length);

      yield* TestClock.adjust(Duration.millis(500));
      yield* Fiber.join(fiber);
      return received;
    }).pipe(Effect.provide(TestClock.layer()), Effect.runPromise);

    const fullText = result
      .filter((e) => e._tag === "Text")
      .map((e) => e.text)
      .join("");
    expect(fullText).toBe("Hello wonderful world!");
    expect(result.at(-1)).toEqual({ _tag: "Done", error: null });
  });

  it("emits slow arrivals immediately with zero delay", async () => {
    const emittedAt = await Effect.gen(function* () {
      const upstream = yield* Queue.unbounded<Event, Cause.Done>();
      const source = Stream.fromQueue(upstream);
      const seen: Array<Event> = [];
      const fiber = yield* paceStream(source, {
        textOf,
        makeText,
        charsPerSecond: 100,
        tickMs: 50,
      }).pipe(
        Stream.runForEach((event) =>
          Effect.sync(() => {
            seen.push(event);
          }),
        ),
        Effect.forkChild({ startImmediately: true }),
      );

      yield* Queue.offer(upstream, { _tag: "Text", text: "Hi!" });
      yield* TestClock.adjust(Duration.zero);
      const afterFirst = seen.length;

      yield* TestClock.adjust(Duration.millis(200));
      yield* Queue.offer(upstream, { _tag: "Text", text: " Yo" });
      yield* TestClock.adjust(Duration.zero);
      const afterSecond = seen.length;

      yield* Queue.end(upstream);
      yield* TestClock.adjust(Duration.zero);
      yield* Fiber.join(fiber);
      return { afterFirst, afterSecond, seen };
    }).pipe(Effect.provide(TestClock.layer()), Effect.runPromise);

    expect(emittedAt.afterFirst).toBe(1);
    expect(emittedAt.afterSecond).toBe(2);
    expect(emittedAt.seen).toEqual([
      { _tag: "Text", text: "Hi!" },
      { _tag: "Text", text: " Yo" },
    ]);
  });

  it("flushes immediately on error events and on external flush signal", async () => {
    const flushedByStop = await Effect.gen(function* () {
      const seen: Array<Event> = [];
      const key = "card:Alice:Morning";
      const source = Stream.fromIterable<Event>([
        { _tag: "Text", text: "A very long response that would take several ticks to finish." },
        { _tag: "Done", error: null },
      ]);
      const fiber = yield* paceStream(source, {
        textOf,
        makeText,
        flushOn,
        flush: awaitReplyFlush(key),
        charsPerSecond: 50,
        tickMs: 50,
      }).pipe(
        Stream.runForEach((event) =>
          Effect.sync(() => {
            seen.push(event);
          }),
        ),
        Effect.forkChild({ startImmediately: true }),
      );

      yield* TestClock.adjust(Duration.zero);
      expect(seen.some((e) => e._tag === "Done")).toBe(false);

      triggerReplyFlush(key);
      yield* TestClock.adjust(Duration.zero);
      yield* Fiber.join(fiber);
      return seen;
    }).pipe(Effect.provide(TestClock.layer()), Effect.runPromise);

    expect(
      flushedByStop
        .filter((e) => e._tag === "Text")
        .map((e) => e.text)
        .join(""),
    ).toBe("A very long response that would take several ticks to finish.");
    expect(flushedByStop.at(-1)).toEqual({ _tag: "Done", error: null });

    const flushedByFailure = await Effect.gen(function* () {
      const seen: Array<Event> = [];
      const gate = yield* Deferred.make<void>();
      const source: Stream.Stream<Event> = Stream.concat(
        Stream.make({ _tag: "Text" as const, text: "Partial text before failure." }),
        Stream.fromEffect(Deferred.await(gate)).pipe(
          Stream.map((): Event => ({ _tag: "Failed", reason: "Provider error" })),
        ),
      );
      const fiber = yield* paceStream(source, {
        textOf,
        makeText,
        flushOn,
        charsPerSecond: 50,
        tickMs: 50,
      }).pipe(
        Stream.runForEach((event) =>
          Effect.sync(() => {
            seen.push(event);
          }),
        ),
        Effect.forkChild({ startImmediately: true }),
      );

      yield* TestClock.adjust(Duration.zero);
      yield* Deferred.succeed(gate, undefined);
      yield* TestClock.adjust(Duration.zero);
      yield* Fiber.join(fiber);
      return seen;
    }).pipe(Effect.provide(TestClock.layer()), Effect.runPromise);

    expect(
      flushedByFailure
        .filter((e) => e._tag === "Text")
        .map((e) => e.text)
        .join(""),
    ).toBe("Partial text before failure.");
    expect(flushedByFailure.at(-1)).toEqual({ _tag: "Failed", reason: "Provider error" });
  });

  it("preserves ordering across multiple group speakers", async () => {
    const received = await Effect.gen(function* () {
      const seen: Array<Event> = [];
      const source = Stream.fromIterable<Event>([
        { _tag: "Speaker", name: "Alice" },
        { _tag: "Text", text: "First speaker line." },
        { _tag: "Speaker", name: "Bob" },
        { _tag: "Text", text: "Second speaker line." },
        { _tag: "Done", error: null },
      ]);
      const fiber = yield* paceStream(source, {
        textOf,
        makeText,
        charsPerSecond: 200,
        tickMs: 25,
      }).pipe(
        Stream.runForEach((event) =>
          Effect.sync(() => {
            seen.push(event);
          }),
        ),
        Effect.forkChild({ startImmediately: true }),
      );
      yield* TestClock.adjust(Duration.millis(500));
      yield* Fiber.join(fiber);
      return seen;
    }).pipe(Effect.provide(TestClock.layer()), Effect.runPromise);

    const bobAt = received.findIndex((e) => e._tag === "Speaker" && e.name === "Bob");
    expect(bobAt).toBeGreaterThan(0);
    const beforeBob = received
      .slice(0, bobAt)
      .filter((e) => e._tag === "Text")
      .map((e) => e.text)
      .join("");
    const afterBob = received
      .slice(bobAt + 1)
      .filter((e) => e._tag === "Text")
      .map((e) => e.text)
      .join("");
    expect(beforeBob).toBe("First speaker line.");
    expect(afterBob).toBe("Second speaker line.");
  });

  it("streams internal_states chunks immediately without pacing delay", async () => {
    const seen = await Effect.gen(function* () {
      const upstream = yield* Queue.unbounded<Event, Cause.Done>();
      const source = Stream.fromQueue(upstream);
      const received: Array<Event> = [];
      const fiber = yield* paceStream(source, {
        textOf,
        makeText,
        charsPerSecond: 20,
        tickMs: 50,
      }).pipe(
        Stream.runForEach((event) =>
          Effect.sync(() => {
            received.push(event);
          }),
        ),
        Effect.forkChild({ startImmediately: true }),
      );

      yield* Queue.offer(upstream, { _tag: "Text", text: "Hi." });
      yield* TestClock.adjust(Duration.zero);
      yield* Queue.offer(upstream, {
        _tag: "Text",
        text: "<internal_states><details><summary>Turn 1</summary>",
      });
      yield* TestClock.adjust(Duration.zero);
      yield* Queue.offer(upstream, {
        _tag: "Text",
        text: "- Hana ↔ David | BOND: +6\n- Very long tracker line that should never pace slowly</details></internal_states>",
      });
      yield* TestClock.adjust(Duration.zero);
      yield* Queue.end(upstream);
      yield* TestClock.adjust(Duration.zero);
      yield* Fiber.join(fiber);
      return received;
    }).pipe(Effect.provide(TestClock.layer()), Effect.runPromise);

    const full = seen
      .filter((e) => e._tag === "Text")
      .map((e) => e.text)
      .join("");
    expect(full).toContain("Very long tracker line that should never pace slowly");
  });
});
