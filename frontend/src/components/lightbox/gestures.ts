import { Mount } from "@effect/ui";
import { Effect, Queue, Schema, Stream } from "effect";

export const MIN_SCALE = 0.35;
export const MAX_SCALE = 4;
export const DEFAULT_MAX_WIDTH = 300;
export const DEFAULT_MAX_HEIGHT = 400;

const WHEEL_STEP = 1.25;
const MIN_INITIAL_BOX = 160;
const VIEWPORT_MARGIN = 48;
const SNAP_STEP = 15;

export type Corner = "nw" | "ne" | "sw" | "se";

export type InteractionMode = "move" | "resize" | "rotate" | "pinch";

export interface Point {
  readonly x: number;
  readonly y: number;
}

export interface BoxSize {
  readonly width: number;
  readonly height: number;
}

export interface OverlayTransform {
  readonly x: number;
  readonly y: number;
  readonly scale: number;
  readonly rotation: number;
}

/** Events produced by direct-manipulation pointer, wheel, and touch gestures on the overlay. */
export type OverlayGestureEvent =
  | {
      readonly _tag: "Measured";
      readonly src: string;
      readonly width: number;
      readonly height: number;
    }
  | { readonly _tag: "Started"; readonly mode: InteractionMode }
  | { readonly _tag: "Transformed"; readonly transform: OverlayTransform }
  | { readonly _tag: "Ended" };

const CORNER_SIGNS: Record<Corner, readonly [number, number]> = {
  nw: [-1, -1],
  ne: [1, -1],
  sw: [-1, 1],
  se: [1, 1],
};

const CORNER_BASE_ANGLE: Record<Corner, number> = {
  nw: 45,
  se: 45,
  ne: 135,
  sw: 135,
};

/** Clamps a scale factor to the overlay's supported bounds. */
export const clampScale = (value: number): number =>
  Math.min(MAX_SCALE, Math.max(MIN_SCALE, Math.round(value * 1000) / 1000));

/** Wraps an angle delta into (-180, 180] so crossing the branch cut never jumps. */
export const normalizeDeltaDeg = (delta: number): number => {
  const wrapped = ((((delta + 180) % 360) + 360) % 360) - 180;
  return wrapped === -180 ? 180 : wrapped;
};

/** Rounds an angle to tenths of a degree without producing negative zero. */
export const roundAngle = (degrees: number): number => {
  const rounded = Math.round(degrees * 10) / 10;
  return rounded === 0 ? 0 : rounded;
};

/** Fits an image's natural dimensions into a compact initial overlay over the viewport. */
export const fitInitialBox = (
  naturalWidth: number,
  naturalHeight: number,
  viewportWidth: number,
  viewportHeight: number,
): BoxSize => {
  const maxWidth = Math.max(
    MIN_INITIAL_BOX,
    Math.min(DEFAULT_MAX_WIDTH, Math.round(viewportWidth * 0.68)),
  );
  const maxHeight = Math.max(
    MIN_INITIAL_BOX,
    Math.min(DEFAULT_MAX_HEIGHT, Math.round(viewportHeight * 0.52)),
  );
  if (naturalWidth <= 0 || naturalHeight <= 0) {
    return { width: maxWidth, height: maxHeight };
  }
  const ratio = Math.min(maxWidth / naturalWidth, maxHeight / naturalHeight);
  return {
    width: Math.max(1, Math.round(naturalWidth * ratio)),
    height: Math.max(1, Math.round(naturalHeight * ratio)),
  };
};

/** Keeps the overlay center reachable within the viewport. */
export const clampPosition = (
  x: number,
  y: number,
  viewportWidth: number,
  viewportHeight: number,
): Point => {
  const limitX = viewportWidth / 2 - VIEWPORT_MARGIN;
  const limitY = viewportHeight / 2 - VIEWPORT_MARGIN;
  if (limitX <= 0 || limitY <= 0) {
    return { x: Math.round(x * 10) / 10, y: Math.round(y * 10) / 10 };
  }
  const cx = Math.min(limitX, Math.max(-limitX, x));
  const cy = Math.min(limitY, Math.max(-limitY, y));
  return { x: Math.round(cx * 10) / 10, y: Math.round(cy * 10) / 10 };
};

/** Computes scale factor from a wheel or trackpad pinch delta. */
export const wheelFactor = (deltaY: number, pinch: boolean): number => {
  const scaled = Math.exp(-deltaY * (pinch ? 0.01 : 0.0022));
  return Math.min(WHEEL_STEP, Math.max(1 / WHEEL_STEP, scaled));
};

/** Resizes proportionally from a corner while keeping the opposite corner pinned at any rotation. */
export const resizeFromCorner = (
  start: OverlayTransform,
  corner: Corner,
  box: BoxSize,
  delta: Point,
): OverlayTransform => {
  const [sx, sy] = CORNER_SIGNS[corner];
  const rad = (start.rotation * Math.PI) / 180;
  const cos = Math.cos(rad);
  const sin = Math.sin(rad);
  const localDx = delta.x * cos + delta.y * sin;
  const localDy = -delta.x * sin + delta.y * cos;
  const diagX = sx * Math.max(1, box.width);
  const diagY = sy * Math.max(1, box.height);
  const growth = (localDx * diagX + localDy * diagY) / (diagX * diagX + diagY * diagY);
  const nextScale = clampScale(start.scale * (1 + growth));
  const ratio = nextScale / start.scale;
  const shiftLocalX = (sx * box.width * (ratio - 1)) / 2;
  const shiftLocalY = (sy * box.height * (ratio - 1)) / 2;
  return {
    x: Math.round((start.x + (shiftLocalX * cos - shiftLocalY * sin)) * 10) / 10,
    y: Math.round((start.y + (shiftLocalX * sin + shiftLocalY * cos)) * 10) / 10,
    scale: nextScale,
    rotation: start.rotation,
  };
};

/** Computes simultaneous pinch resize, freehand twist rotation, and midpoint pan for two fingers. */
export const transformFromPinch = (
  start: OverlayTransform,
  startA: Point,
  startB: Point,
  nextA: Point,
  nextB: Point,
  viewport: BoxSize,
): OverlayTransform => {
  const startDist = Math.max(10, Math.hypot(startB.x - startA.x, startB.y - startA.y));
  const nextDist = Math.max(10, Math.hypot(nextB.x - nextA.x, nextB.y - nextA.y));
  const nextScale = clampScale(start.scale * (nextDist / startDist));
  const ratio = nextScale / start.scale;
  const startAngle = (Math.atan2(startB.y - startA.y, startB.x - startA.x) * 180) / Math.PI;
  const nextAngle = (Math.atan2(nextB.y - nextA.y, nextB.x - nextA.x) * 180) / Math.PI;
  const deltaDeg = normalizeDeltaDeg(nextAngle - startAngle);
  const startMidX = (startA.x + startB.x) / 2;
  const startMidY = (startA.y + startB.y) / 2;
  const nextMidX = (nextA.x + nextB.x) / 2;
  const nextMidY = (nextA.y + nextB.y) / 2;
  const vx = viewport.width / 2 + start.x - startMidX;
  const vy = viewport.height / 2 + start.y - startMidY;
  const rad = (deltaDeg * Math.PI) / 180;
  const cos = Math.cos(rad);
  const sin = Math.sin(rad);
  const nextCenterX = nextMidX + (vx * cos - vy * sin) * ratio;
  const nextCenterY = nextMidY + (vx * sin + vy * cos) * ratio;
  const pos = clampPosition(
    nextCenterX - viewport.width / 2,
    nextCenterY - viewport.height / 2,
    viewport.width,
    viewport.height,
  );
  return {
    x: pos.x,
    y: pos.y,
    scale: nextScale,
    rotation: roundAngle(start.rotation + deltaDeg),
  };
};

/** Picks the Tailwind resize cursor that matches a corner's orientation after rotation. */
export const resizeCursor = (corner: Corner, rotation: number): string => {
  const angle = (((CORNER_BASE_ANGLE[corner] + rotation) % 180) + 180) % 180;
  if (angle < 22.5 || angle >= 157.5) return "cursor-ew-resize";
  if (angle < 67.5) return "cursor-nwse-resize";
  if (angle < 112.5) return "cursor-ns-resize";
  return "cursor-nesw-resize";
};

const isCorner = (value: string | undefined): value is Corner =>
  value === "nw" || value === "ne" || value === "sw" || value === "se";

const viewportSize = (): BoxSize => ({
  width: globalThis.innerWidth || 1024,
  height: globalThis.innerHeight || 768,
});

const angleFromCenter = (point: Point, transform: OverlayTransform, viewport: BoxSize): number =>
  (Math.atan2(
    point.y - (viewport.height / 2 + transform.y),
    point.x - (viewport.width / 2 + transform.x),
  ) *
    180) /
  Math.PI;

type ActiveGesture =
  | { readonly kind: "idle" }
  | {
      readonly kind: "move";
      readonly pointerId: number;
      readonly startPointer: Point;
      readonly startTransform: OverlayTransform;
    }
  | {
      readonly kind: "resize";
      readonly pointerId: number;
      readonly corner: Corner;
      readonly startPointer: Point;
      readonly startBox: BoxSize;
      readonly startTransform: OverlayTransform;
    }
  | {
      readonly kind: "rotate";
      readonly pointerId: number;
      lastAngle: number;
      rawRotation: number;
      readonly startTransform: OverlayTransform;
    }
  | {
      readonly kind: "pinch";
      readonly idA: number;
      readonly idB: number;
      readonly startA: Point;
      readonly startB: Point;
      readonly startTransform: OverlayTransform;
    };

interface GestureHostState {
  transform: OverlayTransform;
  src: string;
  pointers: Map<number, Point>;
  active: ActiveGesture;
}

const measureImage = (img: HTMLImageElement): BoxSize | undefined => {
  if (img.naturalWidth <= 0 || img.naturalHeight <= 0) return undefined;
  const vp = viewportSize();
  return fitInitialBox(img.naturalWidth, img.naturalHeight, vp.width, vp.height);
};

const measuredBoxOf = (node: HTMLElement, expectedSrc: string): BoxSize | undefined => {
  for (const img of node.querySelectorAll("img")) {
    if (!img.complete || img.dataset.overlaySrc !== expectedSrc) continue;
    const box = measureImage(img);
    if (box !== undefined) return box;
  }
  return undefined;
};

const currentBoxOf = (node: HTMLElement): BoxSize => {
  const stage = node.querySelector<HTMLElement>("[data-overlay-stage]");
  const width = stage?.offsetWidth || node.offsetWidth || DEFAULT_MAX_WIDTH;
  const height = stage?.offsetHeight || node.offsetHeight || DEFAULT_MAX_HEIGHT;
  return { width, height };
};

const startSingleGesture = (
  node: HTMLElement,
  state: GestureHostState,
  pointerId: number,
  point: Point,
  handle: string | undefined,
): InteractionMode => {
  if (handle === "rotate") {
    const vp = viewportSize();
    state.active = {
      kind: "rotate",
      pointerId,
      lastAngle: angleFromCenter(point, state.transform, vp),
      rawRotation: state.transform.rotation,
      startTransform: state.transform,
    };
    return "rotate";
  }
  if (isCorner(handle)) {
    state.active = {
      kind: "resize",
      pointerId,
      corner: handle,
      startPointer: point,
      startBox: currentBoxOf(node),
      startTransform: state.transform,
    };
    return "resize";
  }
  state.active = {
    kind: "move",
    pointerId,
    startPointer: point,
    startTransform: state.transform,
  };
  return "move";
};

const startPinchGesture = (state: GestureHostState): boolean => {
  const entries = Array.from(state.pointers.entries());
  const first = entries[0];
  const second = entries[1];
  if (first === undefined || second === undefined) return false;
  state.active = {
    kind: "pinch",
    idA: first[0],
    idB: second[0],
    startA: first[1],
    startB: second[1],
    startTransform: state.transform,
  };
  return true;
};

const stepActiveGesture = (
  state: GestureHostState,
  event: PointerEvent,
): OverlayTransform | undefined => {
  const vp = viewportSize();
  const active = state.active;
  if (active.kind === "move" && active.pointerId === event.pointerId) {
    const pos = clampPosition(
      active.startTransform.x + (event.clientX - active.startPointer.x),
      active.startTransform.y + (event.clientY - active.startPointer.y),
      vp.width,
      vp.height,
    );
    return { ...active.startTransform, x: pos.x, y: pos.y };
  }
  if (active.kind === "resize" && active.pointerId === event.pointerId) {
    const resized = resizeFromCorner(active.startTransform, active.corner, active.startBox, {
      x: event.clientX - active.startPointer.x,
      y: event.clientY - active.startPointer.y,
    });
    const pos = clampPosition(resized.x, resized.y, vp.width, vp.height);
    return { ...resized, x: pos.x, y: pos.y };
  }
  if (active.kind === "rotate" && active.pointerId === event.pointerId) {
    const angle = angleFromCenter(
      { x: event.clientX, y: event.clientY },
      active.startTransform,
      vp,
    );
    active.rawRotation += normalizeDeltaDeg(angle - active.lastAngle);
    active.lastAngle = angle;
    const rotation = event.shiftKey
      ? Math.round(active.rawRotation / SNAP_STEP) * SNAP_STEP
      : roundAngle(active.rawRotation);
    return { ...active.startTransform, rotation };
  }
  if (active.kind === "pinch") {
    const nextA = state.pointers.get(active.idA);
    const nextB = state.pointers.get(active.idB);
    if (nextA === undefined || nextB === undefined) return undefined;
    return transformFromPinch(
      active.startTransform,
      active.startA,
      active.startB,
      nextA,
      nextB,
      vp,
    );
  }
  return undefined;
};

const bindOverlayGestures = (
  node: HTMLElement,
  state: GestureHostState,
  emit: (event: OverlayGestureEvent) => void,
) => {
  const reportLoaded = () => {
    const box = measuredBoxOf(node, state.src);
    if (box !== undefined) {
      emit({ _tag: "Measured", src: state.src, width: box.width, height: box.height });
    }
  };

  const onImageLoad = (event: Event) => {
    const target = event.target;
    if (!(target instanceof HTMLImageElement)) return;
    const imgSrc = target.dataset.overlaySrc;
    if (imgSrc === undefined || imgSrc !== state.src) return;
    const box = measureImage(target);
    if (box !== undefined) {
      emit({ _tag: "Measured", src: imgSrc, width: box.width, height: box.height });
    }
  };

  const onWheel = (event: WheelEvent) => {
    if (node.dataset.scrollView === "true" || event.deltaY === 0) return;
    event.preventDefault();
    const nextScale = clampScale(state.transform.scale * wheelFactor(event.deltaY, event.ctrlKey));
    if (nextScale === state.transform.scale) return;
    const next = { ...state.transform, scale: nextScale };
    state.transform = next;
    emit({ _tag: "Transformed", transform: next });
  };

  const onPointerDown = (event: PointerEvent) => {
    if (event.pointerType === "mouse" && event.button !== 0) return;
    const target = event.target as Element | null;
    if (target?.closest("[data-action]") !== null) return;
    if (node.dataset.scrollView === "true" && target?.closest("[data-overlay-stage]") !== null) {
      return;
    }
    const point = { x: event.clientX, y: event.clientY };
    state.pointers.set(event.pointerId, point);
    if (state.pointers.size >= 2) {
      if (startPinchGesture(state)) emit({ _tag: "Started", mode: "pinch" });
      return;
    }
    const handle = target?.closest<HTMLElement>("[data-handle]")?.dataset.handle;
    const mode = startSingleGesture(node, state, event.pointerId, point, handle);
    emit({ _tag: "Started", mode });
  };

  const onPointerMove = (event: PointerEvent) => {
    if (!state.pointers.has(event.pointerId)) return;
    state.pointers.set(event.pointerId, { x: event.clientX, y: event.clientY });
    const next = stepActiveGesture(state, event);
    if (next === undefined) return;
    event.preventDefault();
    state.transform = next;
    emit({ _tag: "Transformed", transform: next });
  };

  const endPointer = (pointerId: number) => {
    if (!state.pointers.has(pointerId)) return;
    state.pointers.delete(pointerId);
    if (state.pointers.size >= 2) {
      startPinchGesture(state);
      return;
    }
    if (state.pointers.size === 1) {
      const remaining = Array.from(state.pointers.entries())[0];
      if (remaining !== undefined) {
        const mode = startSingleGesture(node, state, remaining[0], remaining[1], undefined);
        emit({ _tag: "Started", mode });
        return;
      }
    }
    state.active = { kind: "idle" };
    emit({ _tag: "Ended" });
  };

  const onPointerUp = (event: PointerEvent) => endPointer(event.pointerId);
  const onWindowBlur = () => {
    if (state.pointers.size === 0) return;
    state.pointers.clear();
    state.active = { kind: "idle" };
    emit({ _tag: "Ended" });
  };

  reportLoaded();
  node.addEventListener("load", onImageLoad, true);
  node.addEventListener("wheel", onWheel, { passive: false });
  node.addEventListener("pointerdown", onPointerDown);
  window.addEventListener("pointermove", onPointerMove, { passive: false });
  window.addEventListener("pointerup", onPointerUp);
  window.addEventListener("pointercancel", onPointerUp);
  window.addEventListener("blur", onWindowBlur);

  return {
    reportLoaded,
    cleanup: () => {
      node.removeEventListener("load", onImageLoad, true);
      node.removeEventListener("wheel", onWheel);
      node.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", onPointerUp);
      window.removeEventListener("pointercancel", onPointerUp);
      window.removeEventListener("blur", onWindowBlur);
    },
  };
};

/** Direct-manipulation move, corner-resize, freehand-rotate, wheel-zoom, and two-finger touch gestures. */
export const OverlayGestures = Mount.makeStream(
  "OverlayGestures",
  {
    args: {
      src: Schema.String,
      x: Schema.Number,
      y: Schema.Number,
      scale: Schema.Number,
      rotation: Schema.Number,
    },
  },
  (node: HTMLElement, initial, changes) => {
    const state: GestureHostState = {
      transform: {
        x: initial.x,
        y: initial.y,
        scale: initial.scale,
        rotation: initial.rotation,
      },
      src: initial.src,
      pointers: new Map(),
      active: { kind: "idle" },
    };
    let reportLoaded: (() => void) | undefined;
    return Stream.callback<OverlayGestureEvent>((queue) =>
      Effect.acquireRelease(
        Effect.sync(() => {
          const bound = bindOverlayGestures(node, state, (event) => {
            Queue.offerUnsafe(queue, event);
          });
          reportLoaded = bound.reportLoaded;
          return bound.cleanup;
        }),
        (cleanup) =>
          Effect.sync(() => {
            reportLoaded = undefined;
            cleanup();
          }),
      ),
    ).pipe(
      Stream.merge(
        changes.pipe(
          Stream.tap((next) =>
            Effect.sync(() => {
              if (state.active.kind === "idle") {
                state.transform = {
                  x: next.x,
                  y: next.y,
                  scale: next.scale,
                  rotation: next.rotation,
                };
              }
              if (next.src !== state.src) {
                state.src = next.src;
                queueMicrotask(() => {
                  if (state.src === next.src) reportLoaded?.();
                });
              }
            }),
          ),
          Stream.drain,
        ),
      ),
    );
  },
);
