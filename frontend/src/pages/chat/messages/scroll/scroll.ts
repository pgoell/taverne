import { Component, Mount } from "@effect/ui";
import { Effect, Schema, Stream } from "effect";

/** The attribute a message carries its index in, for `ScrollToMessage` to find it by. */
export const messageAttribute = "data-message";

/** Distance in pixels from the bottom within which scrolling down re-pins auto-scroll. */
export const BOTTOM_THRESHOLD = 24;

/** Time constant in milliseconds for exponential smooth-scroll easing while streaming. */
export const SMOOTH_TAU_MS = 110;

/** Grace period after an upward scroll gesture during which jitter cannot re-pin auto-scroll. */
export const UPWARD_COOLDOWN_MS = 200;

/** The class that marks the message jumped to; `theme.css` plays it once. */
const found = "message-found";

const upwardKeys = new Set(["ArrowUp", "PageUp", "Home"]);

const isEditableTarget = (target: EventTarget | null): boolean =>
  target instanceof HTMLElement &&
  (target.isContentEditable ||
    target.tagName === "INPUT" ||
    target.tagName === "TEXTAREA" ||
    target.tagName === "SELECT");

/** Snapshot of scroll geometry evaluated when a DOM `scroll` event fires. */
export interface ScrollSnapshot {
  readonly pinned: boolean;
  readonly scrollTop: number;
  readonly expectedTop: number;
  readonly scrollHeight: number;
  readonly lastHeight: number;
  readonly clientHeight: number;
  readonly lastClientHeight: number;
  readonly upwardActive?: boolean;
}

/**
 * Decides whether the scroller stays pinned after a `scroll` event.
 * Programmatic writes within subpixel tolerance leave `pinned` untouched;
 * scrolling upward unpins immediately unless the scroll range merely shrank
 * at the bottom (e.g. a tracker folding into `<details>` or the composer
 * shrinking on send). Re-pinning requires moving closer to the bottom outside
 * an active upward gesture so browser scroll anchoring never pulls the reader
 * back down.
 */
export const nextPinnedOnScroll = (snapshot: ScrollSnapshot): boolean => {
  const maxScroll = Math.max(0, snapshot.scrollHeight - snapshot.clientHeight);
  const prevMaxScroll = Math.max(0, snapshot.lastHeight - snapshot.lastClientHeight);
  if (Math.abs(snapshot.scrollTop - snapshot.expectedTop) <= 1.5) return snapshot.pinned;
  if (snapshot.scrollTop < snapshot.expectedTop - 1.5) {
    const clampedAtBottom = maxScroll < prevMaxScroll && maxScroll - snapshot.scrollTop <= 2;
    return clampedAtBottom ? snapshot.pinned : false;
  }
  if (snapshot.upwardActive === true) return false;
  const prevDistance = prevMaxScroll - snapshot.expectedTop;
  const nextDistance = maxScroll - snapshot.scrollTop;
  if (nextDistance >= prevDistance - 1.5) return snapshot.pinned;
  return nextDistance <= BOTTOM_THRESHOLD ? true : snapshot.pinned;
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
  let touchAnchorY: number | null = null;
  let upwardGestureUntil = 0;

  const nowMs = () => globalThis.performance?.now?.() ?? Date.now();

  const stopLoop = () => {
    if (rafId !== null) {
      globalThis.cancelAnimationFrame?.(rafId);
      rafId = null;
    }
    lastFrameAt = null;
  };

  const syncMetrics = () => {
    expectedTop = node.scrollTop;
    lastHeight = node.scrollHeight;
    lastClientHeight = node.clientHeight;
  };

  const userScrolledUp = () => {
    const top = node.scrollTop;
    if (top >= expectedTop - 1.5) return false;
    const maxScroll = maxScrollOf(node);
    const prevMaxScroll = Math.max(0, lastHeight - lastClientHeight);
    const clampedAtBottom = maxScroll < prevMaxScroll && maxScroll - top <= 2;
    return !clampedAtBottom;
  };

  const unpin = (fromUpwardGesture = false) => {
    pinned = false;
    stopLoop();
    syncMetrics();
    if (fromUpwardGesture) upwardGestureUntil = nowMs() + UPWARD_COOLDOWN_MS;
  };

  const snap = () => {
    stopLoop();
    if (pinned && userScrolledUp()) {
      pinned = false;
    } else if (pinned) {
      node.scrollTop = maxScrollOf(node);
    }
    syncMetrics();
  };

  const finishChase = (target: number) => {
    if (target > node.scrollTop) node.scrollTop = target;
    syncMetrics();
    lastFrameAt = null;
  };

  const stepFrame = (now: number) => {
    rafId = null;
    if (!pinned) {
      lastFrameAt = null;
      return;
    }
    if (userScrolledUp()) {
      unpin();
      return;
    }
    const target = maxScrollOf(node);
    const before = node.scrollTop;
    if (target - before <= 0.5) return finishChase(target);
    const dt = lastFrameAt === null ? 16 : now - lastFrameAt;
    lastFrameAt = now;
    node.scrollTop = computeSmoothStep(before, target, dt);
    if (node.scrollTop <= before) return finishChase(target);
    syncMetrics();
    rafId = target - node.scrollTop > 0.5 ? globalThis.requestAnimationFrame(stepFrame) : null;
    if (rafId === null) lastFrameAt = null;
  };

  const follow = (smooth: boolean) => {
    if (!pinned) {
      const heightDelta = maxScrollOf(node) - Math.max(0, lastHeight - lastClientHeight);
      const topDelta = node.scrollTop - expectedTop;
      if (heightDelta > 0 && Math.abs(topDelta - heightDelta) <= 2) expectedTop = node.scrollTop;
      lastHeight = node.scrollHeight;
      lastClientHeight = node.clientHeight;
      return;
    }
    if (userScrolledUp()) {
      unpin();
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
      syncMetrics();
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
      lastClientHeight,
      upwardActive: nowMs() < upwardGestureUntil,
    });
    if (!next && pinned) stopLoop();
    pinned = next;
    syncMetrics();
  };

  const onWheel = (event: WheelEvent) => {
    if (event.ctrlKey || node.scrollTop <= 0) return;
    if (event.deltaY < 0) unpin(true);
    else if (event.deltaY > 0) upwardGestureUntil = 0;
  };

  const onTouchStart = (event: TouchEvent) => {
    touchAnchorY = event.touches.length === 1 ? (event.touches[0]?.clientY ?? null) : null;
  };

  const onTouchMove = (event: TouchEvent) => {
    if (event.touches.length !== 1) {
      touchAnchorY = null;
      return;
    }
    const y = event.touches[0]?.clientY;
    if (y === undefined) return;
    if (touchAnchorY === null) {
      touchAnchorY = y;
      return;
    }
    if (y > touchAnchorY + 2 && node.scrollTop > 0) {
      unpin(true);
      touchAnchorY = y;
    } else if (y < touchAnchorY - 2) {
      upwardGestureUntil = 0;
      touchAnchorY = y;
    }
  };

  const onTouchEnd = () => {
    touchAnchorY = null;
  };

  const onPointerDown = (event: PointerEvent) => {
    if (node.scrollTop <= 0) return;
    const rect = node.getBoundingClientRect();
    if (rect.width === 0) return;
    if (rect.width > node.clientWidth) {
      if (event.clientX >= rect.left + node.clientWidth) unpin();
      return;
    }
    if (event.pointerType === "mouse" && event.clientX >= rect.right - 10) unpin();
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey) return;
    if (isEditableTarget(event.target) || node.scrollTop <= 0) return;
    if (upwardKeys.has(event.key) || (event.key === " " && event.shiftKey)) unpin(true);
  };

  const onResize = () => {
    const containerChanged = node.clientHeight !== lastClientHeight;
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
    node.addEventListener("keydown", onKeyDown, { passive: true });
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
      const alreadyShifted = Math.max(0, node.scrollTop - expectedTop);
      const remaining = delta - alreadyShifted;
      if (remaining > 0) node.scrollTop += remaining;
      syncMetrics();
    } else {
      if (next.replyKey !== null && next.replyKey !== lastReplyKey) {
        pinned = true;
        upwardGestureUntil = 0;
        expectedTop = node.scrollTop;
      }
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
    node.removeEventListener("keydown", onKeyDown);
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
