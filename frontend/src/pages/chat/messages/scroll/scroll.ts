import { Component, Mount } from "@effect/ui";
import { Effect, Schema, Stream } from "effect";

/** The attribute a message carries its index in, for `ScrollToMessage` to find it by. */
export const messageAttribute = "data-message";

/** Distance in pixels from the bottom within which scrolling down re-pins auto-scroll. */
export const BOTTOM_THRESHOLD = 24;

/** Time constant in milliseconds for exponential smooth-scroll easing while streaming. */
export const SMOOTH_TAU_MS = 110;

/** The class that marks the message jumped to; `theme.css` plays it once. */
const found = "message-found";

/** Snapshot of scroll geometry evaluated when a DOM `scroll` event fires. */
export interface ScrollSnapshot {
  readonly pinned: boolean;
  readonly scrollTop: number;
  readonly expectedTop: number;
  readonly scrollHeight: number;
  readonly lastHeight: number;
  readonly clientHeight: number;
}

/**
 * Decides whether the scroller stays pinned after a `scroll` event.
 * Programmatic writes within subpixel tolerance leave `pinned` untouched;
 * scrolling upward unpins immediately unless content merely shrank while at
 * the bottom (e.g. a tracker folding into `<details>`).
 */
export const nextPinnedOnScroll = (snapshot: ScrollSnapshot): boolean => {
  const maxScroll = Math.max(0, snapshot.scrollHeight - snapshot.clientHeight);
  if (Math.abs(snapshot.scrollTop - snapshot.expectedTop) <= 1.5) return snapshot.pinned;
  if (snapshot.scrollTop < snapshot.expectedTop - 1.5) {
    const shrankAtBottom =
      snapshot.scrollHeight < snapshot.lastHeight && maxScroll - snapshot.scrollTop <= 2;
    return shrankAtBottom ? snapshot.pinned : false;
  }
  return maxScroll - snapshot.scrollTop <= BOTTOM_THRESHOLD ? true : snapshot.pinned;
};

/** Computes the next `scrollTop` value for frame-rate-independent exponential chase. */
export const computeSmoothStep = (current: number, target: number, dtMs: number): number => {
  const remaining = target - current;
  if (remaining <= 1.5) return target;
  const clampedDt = Math.min(Math.max(1, dtMs), 50);
  const alpha = 1 - Math.exp(-clampedDt / SMOOTH_TAU_MS);
  const delta = Math.max(1, remaining * alpha);
  return Math.min(target, current + delta);
};

const prefersReducedMotion = () =>
  globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;

const maxScrollOf = (node: HTMLElement) => Math.max(0, node.scrollHeight - node.clientHeight);

/**
 * Brings message `at` into the middle of the scroller and marks it, in place
 * of opening the chat at its end. The messages arrive after the element, so
 * every change of `size` is another go at finding it, until it is there.
 */
export const ScrollToMessage = Mount.make(
  "ScrollToMessage",
  { args: { at: Schema.Number, size: Schema.Number } },
  (node: HTMLElement, args, changes) => {
    let shown: number | undefined;
    let marked: Element | undefined;
    const show = ({ at }: { readonly at: number }) =>
      Effect.sync(() => {
        if (shown === at) return;
        const message = node.querySelector(`[${messageAttribute}="${at}"]`);
        if (message === null) return;
        shown = at;
        marked?.classList.remove(found);
        marked = message;
        message.classList.add(found);
        message.scrollIntoView({ block: "center" });
      });
    return show(args).pipe(
      Effect.andThen(Stream.runForEach(changes, show)),
      Effect.andThen(Effect.never),
      Effect.as(Component.noop),
    );
  },
);

/** Creates the DOM auto-scroll controller used by [`ScrollToEnd`]. */
export const createAutoScroller = (
  node: HTMLElement,
  initial: {
    readonly first: number;
    readonly streaming: boolean;
    readonly replyKey: string | null;
  },
) => {
  let pinned = true;
  let expectedTop = 0;
  let lastFirst = initial.first;
  let lastHeight = node.scrollHeight;
  let lastClientHeight = node.clientHeight;
  let isStreaming = initial.streaming;
  let lastReplyKey = initial.replyKey;
  let rafId: number | null = null;
  let lastFrameAt: number | null = null;
  let lastTouchY: number | null = null;

  const stopLoop = () => {
    if (rafId !== null) {
      globalThis.cancelAnimationFrame?.(rafId);
      rafId = null;
    }
    lastFrameAt = null;
  };

  const unpin = () => {
    pinned = false;
    stopLoop();
  };

  const snap = () => {
    stopLoop();
    if (pinned) node.scrollTop = maxScrollOf(node);
    expectedTop = node.scrollTop;
    lastHeight = node.scrollHeight;
    lastClientHeight = node.clientHeight;
  };

  const stepFrame = (now: number) => {
    rafId = null;
    if (!pinned) {
      lastFrameAt = null;
      return;
    }
    const target = maxScrollOf(node);
    const before = node.scrollTop;
    if (target - before <= 0.5) {
      if (target > before) node.scrollTop = target;
      expectedTop = node.scrollTop;
      lastHeight = node.scrollHeight;
      lastFrameAt = null;
      return;
    }
    const dt = lastFrameAt === null ? 16 : now - lastFrameAt;
    lastFrameAt = now;
    const next = computeSmoothStep(before, target, dt);
    node.scrollTop = next;
    if (node.scrollTop <= before) {
      node.scrollTop = target;
      expectedTop = node.scrollTop;
      lastHeight = node.scrollHeight;
      lastFrameAt = null;
      return;
    }
    expectedTop = node.scrollTop;
    lastHeight = node.scrollHeight;
    if (target - node.scrollTop > 0.5) {
      rafId = globalThis.requestAnimationFrame(stepFrame);
    } else {
      lastFrameAt = null;
    }
  };

  const follow = (smooth: boolean) => {
    if (!pinned) {
      lastHeight = node.scrollHeight;
      return;
    }
    if (
      !smooth ||
      prefersReducedMotion() ||
      typeof globalThis.requestAnimationFrame !== "function"
    ) {
      snap();
      return;
    }
    const target = maxScrollOf(node);
    if (target <= node.scrollTop + 0.5) {
      lastHeight = node.scrollHeight;
      return;
    }
    if (rafId === null) {
      lastFrameAt = null;
      rafId = globalThis.requestAnimationFrame(stepFrame);
    }
  };

  const onScroll = () => {
    const next = nextPinnedOnScroll({
      pinned,
      scrollTop: node.scrollTop,
      expectedTop,
      scrollHeight: node.scrollHeight,
      lastHeight,
      clientHeight: node.clientHeight,
    });
    if (!next && pinned) stopLoop();
    pinned = next;
    expectedTop = node.scrollTop;
    lastHeight = node.scrollHeight;
  };

  const onWheel = (event: WheelEvent) => {
    if (event.deltaY < 0) unpin();
  };

  const onTouchStart = (event: TouchEvent) => {
    lastTouchY = event.touches[0]?.clientY ?? null;
  };

  const onTouchMove = (event: TouchEvent) => {
    const y = event.touches[0]?.clientY;
    if (y !== undefined && lastTouchY !== null && y > lastTouchY + 2) unpin();
    if (y !== undefined) lastTouchY = y;
  };

  const onTouchEnd = () => {
    lastTouchY = null;
  };

  const onPointerDown = (event: PointerEvent) => {
    const rect = node.getBoundingClientRect();
    if (rect.width > node.clientWidth && event.clientX >= rect.left + node.clientWidth) unpin();
  };

  const onResize = () => {
    const containerChanged = node.clientHeight !== lastClientHeight;
    lastClientHeight = node.clientHeight;
    if (containerChanged) {
      snap();
    } else {
      follow(isStreaming);
    }
  };

  const observer = typeof ResizeObserver === "function" ? new ResizeObserver(onResize) : null;

  const start = () => {
    snap();
    node.addEventListener("scroll", onScroll, { passive: true });
    node.addEventListener("wheel", onWheel, { passive: true });
    node.addEventListener("touchstart", onTouchStart, { passive: true });
    node.addEventListener("touchmove", onTouchMove, { passive: true });
    node.addEventListener("touchend", onTouchEnd, { passive: true });
    node.addEventListener("pointerdown", onPointerDown, { passive: true });
    if (observer !== null) {
      observer.observe(node);
      for (const child of node.children) observer.observe(child);
    }
  };

  const update = (next: {
    readonly first: number;
    readonly streaming: boolean;
    readonly replyKey: string | null;
  }) => {
    if (next.first < lastFirst && !pinned) {
      const delta = node.scrollHeight - lastHeight;
      if (delta > 0) node.scrollTop += delta;
      expectedTop = node.scrollTop;
      lastHeight = node.scrollHeight;
    } else {
      if (next.replyKey !== null && next.replyKey !== lastReplyKey) pinned = true;
      isStreaming = next.streaming;
      follow(isStreaming);
    }
    lastFirst = next.first;
    lastReplyKey = next.replyKey;
  };

  const dispose = () => {
    stopLoop();
    observer?.disconnect();
    node.removeEventListener("scroll", onScroll);
    node.removeEventListener("wheel", onWheel);
    node.removeEventListener("touchstart", onTouchStart);
    node.removeEventListener("touchmove", onTouchMove);
    node.removeEventListener("touchend", onTouchEnd);
    node.removeEventListener("pointerdown", onPointerDown);
  };

  return { start, update, dispose };
};

/**
 * Holds the message list at its end on mount and follows streaming replies
 * smoothly via `requestAnimationFrame` without fighting upward user scrolls.
 * Re-pins when the reader scrolls back to the bottom or starts a new reply,
 * and preserves scroll offset when older messages are prepended while unpinned.
 */
export const ScrollToEnd = Mount.make(
  "ScrollToEnd",
  {
    args: {
      size: Schema.Number,
      first: Schema.Number,
      streaming: Schema.Boolean,
      replyKey: Schema.NullOr(Schema.String),
    },
  },
  (node: HTMLElement, initial, changes) =>
    Effect.scoped(
      Effect.acquireRelease(
        Effect.sync(() => {
          const scroller = createAutoScroller(node, initial);
          scroller.start();
          return scroller;
        }),
        (scroller) => Effect.sync(scroller.dispose),
      ).pipe(
        Effect.andThen((scroller) =>
          Stream.runForEach(changes, (next) => Effect.sync(() => scroller.update(next))),
        ),
        Effect.andThen(Effect.never),
      ),
    ).pipe(Effect.as(Component.noop)),
);
