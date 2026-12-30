import { type Cause, Clock, Deferred, Duration, Effect, Fiber, Queue, Stream } from "effect";
import { trackerStartOffset } from "../prose/scripts/sections.ts";

/** Comfortable reading-plus pace so fast models stay easy to follow without making readers wait. */
export const DEFAULT_CHARS_PER_SECOND = 85;

/** Cadence between paced emissions in milliseconds (~31 Hz). */
export const DEFAULT_TICK_MS = 32;

const MAX_ELAPSED_MS = 1000;
const MAX_TAG_LOOKAHEAD = 512;

const tagOpener = /^<(?:\/?[A-Za-z][\w:-]*|!--)/;
const opaqueBlockOpener = /^<(style|svg)\b/i;
const instantBlockOpen = /<internal_states(?=[ \t/>])|<!--\s*GFX_START\s*-->/i;
const instantBlockOpenAll = /<internal_states(?=[ \t/>])|<!--\s*GFX_START\s*-->/gi;
const instantBlockClose = /<\/internal_states\s*>|<!--\s*GFX_END\s*-->/i;
const instantBlockCloseAll = /<\/internal_states\s*>|<!--\s*GFX_END\s*-->/gi;

/** A single paced slice taken from a buffered text string. */
export interface PacedChunk {
  readonly chunk: string;
  readonly rest: string;
  readonly spent: number;
  /** Whether the slice ended inside an unclosed instant-stream block (such as `<internal_states>`). */
  readonly instant?: boolean;
}

const opaqueBlockEnd = (buffer: string, from: number): number | undefined => {
  const match = opaqueBlockOpener.exec(buffer.slice(from, from + 16));
  if (match === null) return undefined;
  const tag = match[1]?.toLowerCase();
  if (tag === undefined) return undefined;
  const closePattern = new RegExp(`</${tag}\\s*>`, "i");
  const found = closePattern.exec(buffer.slice(from));
  return found === null ? undefined : from + found.index + found[0].length;
};

const tagEnd = (buffer: string, from: number): number | undefined => {
  const opaque = opaqueBlockEnd(buffer, from);
  if (opaque !== undefined) return opaque;
  const preview = buffer.slice(from, from + MAX_TAG_LOOKAHEAD);
  if (!tagOpener.test(preview)) return undefined;
  const close = preview.startsWith("<!--") ? preview.indexOf("-->") : preview.indexOf(">");
  if (close < 0) return undefined;
  return from + close + (preview.startsWith("<!--") ? 3 : 1);
};

const codePointWidth = (buffer: string, index: number): number => {
  const code = buffer.charCodeAt(index);
  return code >= 0xd800 && code <= 0xdbff && index + 1 < buffer.length ? 2 : 1;
};

const straddlesSeam = (joined: string, seam: number, pattern: RegExp): boolean => {
  for (const match of joined.matchAll(pattern)) {
    const start = match.index ?? 0;
    const end = start + match[0].length;
    if (start < seam && end > seam) return true;
  }
  return false;
};

const hasUnclosedOpener = (emitted: string): boolean => {
  let lastOpenEnd = -1;
  for (const match of emitted.matchAll(instantBlockOpenAll)) {
    lastOpenEnd = (match.index ?? 0) + match[0].length;
  }
  return lastOpenEnd >= 0 && !instantBlockClose.test(emitted.slice(lastOpenEnd));
};

const tagBoundaryIn = (buffer: string, emitted: string): number | undefined => {
  if (
    emitted !== "" &&
    (hasUnclosedOpener(emitted) ||
      straddlesSeam(emitted + buffer, emitted.length, instantBlockOpenAll))
  ) {
    return 0;
  }
  const hit = instantBlockOpen.exec(buffer);
  return hit === null ? undefined : hit.index;
};

const instantCloseEnd = (buffer: string, from: number, emitted = ""): number | undefined => {
  if (from === 0 && emitted !== "") {
    const joined = emitted + buffer;
    for (const match of joined.matchAll(instantBlockCloseAll)) {
      const start = match.index ?? 0;
      const end = start + match[0].length;
      if (start < emitted.length && end > emitted.length) return end - emitted.length;
    }
  }
  const found = instantBlockClose.exec(buffer.slice(from));
  return found === null ? undefined : from + found.index + found[0].length;
};

const makeSlice = (chunk: string, rest: string, spent: number, instant: boolean): PacedChunk =>
  instant ? { chunk, rest, spent, instant: true } : { chunk, rest, spent };

const nextTagBoundary = (buffer: string, from: number, emitted: string): number | undefined => {
  const offset = tagBoundaryIn(buffer.slice(from), emitted);
  return offset === undefined ? undefined : from + offset;
};

const trailingTrackerAt = (buffer: string, emitted: string): number | undefined => {
  const offset = trackerStartOffset(emitted + buffer);
  return offset === undefined ? undefined : Math.max(0, offset - emitted.length);
};

interface Cursor {
  at: number;
  spent: number;
  instant: boolean;
  tagBoundary: number | undefined;
  readonly trackerBoundary: number | undefined;
}

const enterTagInstant = (buffer: string, cursor: Cursor, emitted = "") => {
  const closed = instantCloseEnd(buffer, cursor.at, emitted);
  if (closed === undefined) {
    cursor.at = buffer.length;
    cursor.instant = true;
    cursor.tagBoundary = undefined;
    return;
  }
  cursor.at = closed;
  cursor.instant = false;
  cursor.tagBoundary = nextTagBoundary(buffer, cursor.at, "");
};

const consumeInstantAtCursor = (buffer: string, cursor: Cursor): boolean => {
  if (cursor.tagBoundary !== undefined && cursor.at >= cursor.tagBoundary) {
    enterTagInstant(buffer, cursor);
    return true;
  }
  if (cursor.trackerBoundary !== undefined && cursor.at >= cursor.trackerBoundary) {
    cursor.at = buffer.length;
    return true;
  }
  return false;
};

const stepNormal = (buffer: string, cursor: Cursor) => {
  if (consumeInstantAtCursor(buffer, cursor)) return;
  if (buffer.charCodeAt(cursor.at) === 60) {
    const end = tagEnd(buffer, cursor.at);
    if (end !== undefined) {
      cursor.at = end;
      return;
    }
  }
  cursor.at += codePointWidth(buffer, cursor.at);
  cursor.spent += 1;
};

const absorbTrailingTags = (buffer: string, cursor: Cursor) => {
  while (!cursor.instant && cursor.at < buffer.length && buffer.charCodeAt(cursor.at) === 60) {
    if (consumeInstantAtCursor(buffer, cursor)) continue;
    const end = tagEnd(buffer, cursor.at);
    if (end === undefined) break;
    cursor.at = end;
  }
};

/**
 * Slices up to `budget` visible characters from `buffer` without splitting
 * UTF-16 surrogate pairs or complete HTML/custom tags. Complete tags,
 * `<style>`/`<svg>` blocks, `<internal_states>` blocks and trailing
 * plain-Markdown tracker blocks emit immediately at zero visible-character cost
 * so prose paces smoothly while internal state metadata streams instantly.
 */
export const takePacedChunk = (
  buffer: string,
  budget: number,
  inInstant = false,
  emitted = "",
): PacedChunk => {
  if (buffer.length === 0) return makeSlice("", "", 0, inInstant);
  const cursor: Cursor = {
    at: 0,
    spent: 0,
    instant: inInstant,
    tagBoundary: undefined,
    trackerBoundary: inInstant ? undefined : trailingTrackerAt(buffer, emitted),
  };
  if (cursor.instant) enterTagInstant(buffer, cursor, emitted);
  else cursor.tagBoundary = nextTagBoundary(buffer, 0, emitted);

  if (!cursor.instant) consumeInstantAtCursor(buffer, cursor);

  const target = Math.floor(budget);
  while (cursor.at < buffer.length && !cursor.instant && cursor.spent < target) {
    stepNormal(buffer, cursor);
  }
  if (!cursor.instant) consumeInstantAtCursor(buffer, cursor);
  absorbTrailingTags(buffer, cursor);
  return makeSlice(
    buffer.slice(0, cursor.at),
    buffer.slice(cursor.at),
    cursor.spent,
    cursor.instant,
  );
};

/** Configuration for pacing text emissions in a reply event stream. */
export interface PaceOptions<A> {
  /** Extracts the text payload from an item to pace, or undefined for non-text items. */
  readonly textOf: (item: A) => string | undefined;
  /** Rebuilds a text item for a paced slice. */
  readonly makeText: (text: string) => A;
  /** Items that pass through immediately without waiting behind buffered text. */
  readonly immediate?: (item: A) => boolean;
  /** Items that flush all buffered text immediately before passing through. */
  readonly flushOn?: (item: A) => boolean;
  /** Optional external signal that flushes buffered text immediately. */
  readonly flush?: Effect.Effect<void>;
  /** Target pace in visible characters per second. */
  readonly charsPerSecond?: number;
  /** Interval between paced ticks in milliseconds. */
  readonly tickMs?: number;
}

type Pending<A> =
  | { readonly kind: "text"; text: string }
  | { readonly kind: "item"; readonly item: A };

const flushListeners = new Map<string, Set<() => void>>();

const registerReplyFlush = (key: string, onFlush: () => void): (() => void) => {
  let set = flushListeners.get(key);
  if (set === undefined) {
    set = new Set();
    flushListeners.set(key, set);
  }
  set.add(onFlush);
  return () => {
    set.delete(onFlush);
    if (set.size === 0) flushListeners.delete(key);
  };
};

/** Flushes any active paced stream for `key` immediately. */
export const triggerReplyFlush = (key: string): void => {
  const set = flushListeners.get(key);
  if (set === undefined) return;
  for (const listener of set) listener();
};

/** Builds an effect that completes once `triggerReplyFlush(key)` is called. */
export const awaitReplyFlush = (key: string): Effect.Effect<void> =>
  Effect.callback<void>((resume) => {
    const unregister = registerReplyFlush(key, () => resume(Effect.void));
    return Effect.sync(unregister);
  });

interface PaceState<A> {
  readonly pending: Array<Pending<A>>;
  flushed: boolean;
  upstreamDone: boolean;
  failed: boolean;
  wake: Deferred.Deferred<void> | null;
  readonly flushSignal: Deferred.Deferred<void>;
}

const signalWake = <A>(state: PaceState<A>) => {
  if (state.wake === null) return;
  const gate = state.wake;
  state.wake = null;
  Deferred.doneUnsafe(gate, Effect.void);
};

const signalFlush = <A>(state: PaceState<A>) => {
  Deferred.doneUnsafe(state.flushSignal, Effect.void);
  signalWake(state);
};

const drainAll = <A, E>(
  state: PaceState<A>,
  out: Queue.Queue<A, E | Cause.Done>,
  makeText: (text: string) => A,
) => {
  while (state.pending.length > 0) {
    const head = state.pending.shift();
    if (head === undefined) break;
    if (head.kind === "text") {
      if (head.text !== "") Queue.offerUnsafe(out, makeText(head.text));
    } else {
      Queue.offerUnsafe(out, head.item);
    }
  }
};

const drainLeadingItems = <A, E>(state: PaceState<A>, out: Queue.Queue<A, E | Cause.Done>) => {
  while (state.pending[0]?.kind === "item") {
    const head = state.pending.shift();
    if (head?.kind === "item") Queue.offerUnsafe(out, head.item);
  }
};

const pushText = <A>(state: PaceState<A>, text: string) => {
  if (text === "") return;
  const tail = state.pending.at(-1);
  if (tail?.kind === "text") {
    tail.text += text;
  } else {
    state.pending.push({ kind: "text", text });
  }
};

const consumeUpstreamItem = <A, E>(
  state: PaceState<A>,
  out: Queue.Queue<A, E | Cause.Done>,
  options: PaceOptions<A>,
  item: A,
) => {
  if (options.immediate?.(item) === true) {
    Queue.offerUnsafe(out, item);
    return;
  }
  if (options.flushOn?.(item) === true) {
    state.flushed = true;
    drainAll(state, out, options.makeText);
    Queue.offerUnsafe(out, item);
    signalFlush(state);
    return;
  }
  if (state.flushed) {
    Queue.offerUnsafe(out, item);
    return;
  }
  const text = options.textOf(item);
  if (text !== undefined) {
    pushText(state, text);
  } else {
    state.pending.push({ kind: "item", item });
  }
  signalWake(state);
};

interface BudgetClock {
  budget: number;
  lastEmitAt: number | null;
  instant: boolean;
  emitted: string;
}

const emitFromHead = <A, E>(
  state: PaceState<A>,
  out: Queue.Queue<A, E | Cause.Done>,
  makeText: (text: string) => A,
  clock: BudgetClock,
  now: number,
  charsPerSecond: number,
  maxBurst: number,
) => {
  const head = state.pending[0];
  if (head?.kind !== "text") return;
  if (clock.lastEmitAt !== null) {
    const elapsed = Math.min(Math.max(0, now - clock.lastEmitAt), MAX_ELAPSED_MS);
    clock.budget = Math.min(maxBurst, clock.budget + (elapsed / 1000) * charsPerSecond);
  }
  clock.lastEmitAt = now;
  const { chunk, rest, spent, instant } = takePacedChunk(
    head.text,
    clock.budget,
    clock.instant,
    clock.emitted,
  );
  clock.instant = instant === true;
  if (chunk !== "") {
    Queue.offerUnsafe(out, makeText(chunk));
    clock.emitted += chunk;
  }
  clock.budget = Math.max(0, clock.budget - spent);
  if (rest === "") {
    state.pending.shift();
    if (state.pending[0]?.kind === "item") {
      clock.instant = false;
      clock.emitted = "";
    }
    drainLeadingItems(state, out);
  } else {
    head.text = rest;
  }
};

const waitForWork = <A>(state: PaceState<A>): Effect.Effect<void> =>
  Effect.suspend(() => {
    if (state.pending.length > 0 || state.upstreamDone) return Effect.void;
    const gate = Deferred.makeUnsafe<void>();
    state.wake = gate;
    return Deferred.await(gate);
  });

const finishIfDone = <A, E>(state: PaceState<A>, out: Queue.Queue<A, E | Cause.Done>): boolean => {
  if (!state.upstreamDone) return false;
  if (!state.failed) Queue.endUnsafe(out);
  return true;
};

const sleepTick = <A>(state: PaceState<A>, tickDuration: Duration.Duration): Effect.Effect<void> =>
  Effect.raceFirst(Effect.sleep(tickDuration), Deferred.await(state.flushSignal));

const hasMoreText = <A>(state: PaceState<A>): boolean =>
  state.pending[0]?.kind === "text" && !state.flushed;

const drainReady = <A, E>(
  state: PaceState<A>,
  out: Queue.Queue<A, E | Cause.Done>,
  makeText: (text: string) => A,
) => {
  drainLeadingItems(state, out);
  if (state.flushed) drainAll(state, out, makeText);
};

const runConsumer = <A, E>(
  state: PaceState<A>,
  out: Queue.Queue<A, E | Cause.Done>,
  makeText: (text: string) => A,
  charsPerSecond: number,
  maxBurst: number,
  tickDuration: Duration.Duration,
): Effect.Effect<void> =>
  Effect.gen(function* () {
    const clock: BudgetClock = { budget: maxBurst, lastEmitAt: null, instant: false, emitted: "" };
    while (true) {
      if (state.pending[0]?.kind === "item") {
        clock.instant = false;
        clock.emitted = "";
      }
      drainReady(state, out, makeText);
      if (state.pending.length === 0) {
        if (finishIfDone(state, out)) return;
        clock.budget = maxBurst;
        clock.lastEmitAt = null;
        yield* waitForWork(state);
        continue;
      }
      const now = yield* Clock.currentTimeMillis;
      emitFromHead(state, out, makeText, clock, now, charsPerSecond, maxBurst);
      if (hasMoreText(state)) yield* sleepTick(state, tickDuration);
    }
  });

/**
 * Rate-limits text items in `stream` to a readable pace while preserving exact
 * ordering with non-text control events. Slow arrivals emit immediately without
 * added latency, and fast bursts spread smoothly across ticks.
 */
export const paceStream = <A, E, R>(
  stream: Stream.Stream<A, E, R>,
  options: PaceOptions<A>,
): Stream.Stream<A, E, R> => {
  const charsPerSecond = options.charsPerSecond ?? DEFAULT_CHARS_PER_SECOND;
  const tickMs = options.tickMs ?? DEFAULT_TICK_MS;
  const maxBurst = Math.max(4, Math.ceil((charsPerSecond * tickMs) / 1000) + 1);
  const tickDuration = Duration.millis(tickMs);

  return Stream.callback<A, E, R>((out) =>
    Effect.gen(function* () {
      const state: PaceState<A> = {
        pending: [],
        flushed: false,
        upstreamDone: false,
        failed: false,
        wake: null,
        flushSignal: Deferred.makeUnsafe<void>(),
      };

      const flushNow = () => {
        if (state.flushed) return;
        state.flushed = true;
        drainAll(state, out, options.makeText);
        signalFlush(state);
      };

      if (options.flush !== undefined) {
        yield* options.flush.pipe(
          Effect.tap(() => Effect.sync(flushNow)),
          Effect.ignore,
          Effect.forkScoped({ startImmediately: true }),
        );
      }

      const producer = yield* stream.pipe(
        Stream.runForEach((item) =>
          Effect.sync(() => {
            consumeUpstreamItem(state, out, options, item);
          }),
        ),
        Effect.matchCause({
          onSuccess: () => {
            state.upstreamDone = true;
            signalWake(state);
          },
          onFailure: (cause) => {
            state.flushed = true;
            state.failed = true;
            state.upstreamDone = true;
            drainAll(state, out, options.makeText);
            Queue.failCauseUnsafe(out, cause);
            signalFlush(state);
          },
        }),
        Effect.forkScoped({ startImmediately: true }),
      );

      const consumer = yield* runConsumer(
        state,
        out,
        options.makeText,
        charsPerSecond,
        maxBurst,
        tickDuration,
      ).pipe(Effect.forkScoped({ startImmediately: true }));

      yield* Effect.addFinalizer(() =>
        Effect.all([Fiber.interrupt(producer), Fiber.interrupt(consumer)], { discard: true }),
      );
    }),
  );
};
