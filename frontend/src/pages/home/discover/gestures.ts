import { Mount } from "@effect/ui";
import { Effect, Queue, Schema, Stream } from "effect";

/** Events produced by pointer swipe gestures on the active card. */
export type CardGestureEvent =
  | { readonly _tag: "Move"; readonly dx: number; readonly dy: number; readonly allowUp: boolean }
  | { readonly _tag: "End"; readonly dx: number; readonly dy: number; readonly allowUp: boolean }
  | { readonly _tag: "Cancel" };

/** Events produced by desktop keyboard shortcuts on the discover page. */
export type DeckKeyEvent = "pass" | "chat" | "fav" | "undo";

interface PointerTrack {
  pointerId: number | null;
  startX: number;
  startY: number;
  allowUp: boolean;
  mode: "idle" | "horizontal" | "up" | "scroll";
  suppressClick: boolean;
}

const lockMode = (
  dx: number,
  dy: number,
  allowUp: boolean,
): "idle" | "horizontal" | "up" | "scroll" => {
  if (Math.hypot(dx, dy) < 12) return "idle";
  const absX = Math.abs(dx);
  const absY = Math.abs(dy);
  if (absX >= absY * 1.15) return "horizontal";
  if (allowUp && dy < 0 && absY >= absX * 1.15) return "up";
  return "scroll";
};

const bindCardGestures = (node: HTMLElement, send: (event: CardGestureEvent) => void) => {
  const track: PointerTrack = {
    pointerId: null,
    startX: 0,
    startY: 0,
    allowUp: false,
    mode: "idle",
    suppressClick: false,
  };

  const onDown = (event: PointerEvent) => {
    if (event.button !== 0 || track.pointerId !== null) return;
    const target = event.target as Element | null;
    if (target?.closest("a") !== null) return;
    const isMouse = event.pointerType === "mouse";
    const fromHandle = target?.closest("[data-swipe-up]") !== null;
    const atBottom = node.scrollTop + node.clientHeight >= node.scrollHeight - 4;
    track.pointerId = event.pointerId;
    track.startX = event.clientX;
    track.startY = event.clientY;
    track.allowUp = isMouse || fromHandle || atBottom;
    track.mode = "idle";
  };

  const onMove = (event: PointerEvent) => {
    if (track.pointerId !== event.pointerId || track.mode === "scroll") return;
    const dx = event.clientX - track.startX;
    const dy = event.clientY - track.startY;
    if (track.mode === "idle") {
      const next = lockMode(dx, dy, track.allowUp);
      track.mode = next;
      if (next === "idle" || next === "scroll") return;
      node.setPointerCapture?.(event.pointerId);
    }
    event.preventDefault();
    send({ _tag: "Move", dx, dy, allowUp: track.mode === "up" });
  };

  const finish = (event: PointerEvent, cancelled: boolean) => {
    if (track.pointerId !== event.pointerId) return;
    const mode = track.mode;
    track.pointerId = null;
    track.mode = "idle";
    if (mode !== "horizontal" && mode !== "up") return;
    track.suppressClick = true;
    queueMicrotask(() => {
      track.suppressClick = false;
    });
    if (cancelled) {
      send({ _tag: "Cancel" });
      return;
    }
    send({
      _tag: "End",
      dx: event.clientX - track.startX,
      dy: event.clientY - track.startY,
      allowUp: mode === "up",
    });
  };

  const onUp = (event: PointerEvent) => finish(event, false);
  const onCancel = (event: PointerEvent) => finish(event, true);
  const onClickCapture = (event: MouseEvent) => {
    if (!track.suppressClick) return;
    event.preventDefault();
    event.stopPropagation();
    track.suppressClick = false;
  };

  node.addEventListener("pointerdown", onDown);
  node.addEventListener("pointermove", onMove);
  node.addEventListener("pointerup", onUp);
  node.addEventListener("pointercancel", onCancel);
  node.addEventListener("click", onClickCapture, true);
  return () => {
    node.removeEventListener("pointerdown", onDown);
    node.removeEventListener("pointermove", onMove);
    node.removeEventListener("pointerup", onUp);
    node.removeEventListener("pointercancel", onCancel);
    node.removeEventListener("click", onClickCapture, true);
  };
};

/** Pointer drag gestures (left, right, and up) that preserve vertical scrolling inside the card. */
export const CardGestures = Mount.makeStream("DiscoverCardGestures", {}, (node: HTMLElement) =>
  Stream.callback<CardGestureEvent>((queue) =>
    Effect.acquireRelease(
      Effect.sync(() =>
        bindCardGestures(node, (event) => {
          Queue.offerUnsafe(queue, event);
        }),
      ),
      (cleanup) => Effect.sync(cleanup),
    ),
  ),
);

const keyAction = (key: string): DeckKeyEvent | undefined => {
  if (key === "ArrowLeft") return "pass";
  if (key === "ArrowRight") return "chat";
  if (key === "ArrowUp") return "fav";
  if (key === "z" || key === "Z" || key === "Backspace") return "undo";
  return undefined;
};

/** Window keyboard shortcuts for swiping through the deck on desktop. */
export const DeckKeys = Mount.makeStream(
  "DiscoverDeckKeys",
  { args: { disabled: Schema.Boolean } },
  (_node: HTMLElement, initial, changes) => {
    let disabled = initial.disabled;
    return Stream.callback<DeckKeyEvent>((queue) =>
      Effect.acquireRelease(
        Effect.sync(() => {
          const onKey = (event: KeyboardEvent) => {
            if (disabled || event.metaKey || event.ctrlKey || event.altKey) return;
            const target = event.target as HTMLElement | null;
            if (target && ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName)) return;
            const action = keyAction(event.key);
            if (action === undefined) return;
            event.preventDefault();
            Queue.offerUnsafe(queue, action);
          };
          window.addEventListener("keydown", onKey);
          return () => window.removeEventListener("keydown", onKey);
        }),
        (cleanup) => Effect.sync(cleanup),
      ),
    ).pipe(
      Stream.merge(
        changes.pipe(
          Stream.tap((next) =>
            Effect.sync(() => {
              disabled = next.disabled;
            }),
          ),
          Stream.drain,
        ),
      ),
    );
  },
);
