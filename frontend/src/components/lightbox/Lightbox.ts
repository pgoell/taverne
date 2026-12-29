import { Mount, UiSchema } from "@effect/ui";
import { Html, HtmlSubscription } from "@effect/ui/html";
import { Effect, Queue, Schema, Stream } from "effect";
import { ChevronLeft, ChevronRight, RotateCcw, RotateCw, X, ZoomIn, ZoomOut } from "lucide";
import { cn } from "../ui/cn.ts";
import { Icon } from "../ui/Icon.ts";

/** One picture shown inside [`Lightbox`]. */
export const LightboxItem = Schema.Struct({
  src: Schema.String,
  preview: Schema.optional(Schema.String),
  title: Schema.String,
  subtitle: Schema.optional(Schema.String),
  chatHref: Schema.optional(Schema.String),
  editHref: Schema.optional(Schema.String),
});
export type LightboxItem = typeof LightboxItem.Type;

/** What a page keeps in its model while [`Lightbox`] is open. */
export const LightboxState = Schema.Struct({
  items: Schema.Array(LightboxItem),
  index: Schema.Number,
});
export type LightboxState = typeof LightboxState.Type;

const MIN_SCALE = 0.5;
const MAX_SCALE = 5;
const ZOOM_FACTOR = 1.25;

/** Clamps a zoom scale factor to the viewer's supported bounds. */
export const clampScale = (value: number): number =>
  Math.min(MAX_SCALE, Math.max(MIN_SCALE, Math.round(value * 100) / 100));

/** Steps zoom in or out by one increment. */
export const stepScale = (current: number, direction: "in" | "out"): number =>
  clampScale(direction === "in" ? current * ZOOM_FACTOR : current / ZOOM_FACTOR);

const LightboxMessage = UiSchema.TaggedEnum({
  ClickedClose: {},
  ClickedBackdrop: {},
  ClickedStep: { by: Schema.Number },
  ZoomedBy: { factor: Schema.Number },
  SetScale: { scale: Schema.Number },
  RotatedBy: { degrees: Schema.Number },
  PannedBy: { dx: Schema.Number, dy: Schema.Number },
  ClickedReset: {},
  DoubleClickedImage: {},
  LoadedImage: { src: Schema.String },
  FailedImage: { src: Schema.String },
});
type LightboxMessage = typeof LightboxMessage.Type;

type H = Html.H<LightboxMessage>;

const LightboxEvents = UiSchema.TaggedEnum({
  Closed: {},
});

const LightboxModel = Schema.Struct({
  index: Schema.Number,
  scale: Schema.Number,
  rotation: Schema.Number,
  panX: Schema.Number,
  panY: Schema.Number,
  loaded: Schema.String,
  failed: Schema.String,
});
type LightboxModel = typeof LightboxModel.Type;

const LightboxDef = Html.component({
  name: "Lightbox",
  props: Schema.Struct({
    items: Schema.Array(LightboxItem),
    initialIndex: Schema.Number,
  }),
  model: LightboxModel,
  message: LightboxMessage,
  events: LightboxEvents,
});

const clampIndex = (index: number, count: number): number =>
  count <= 0 ? 0 : ((index % count) + count) % count;

const touchDistance = (touches: TouchList): number => {
  const a = touches[0];
  const b = touches[1];
  if (a === undefined || b === undefined) return 0;
  return Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY);
};

interface GestureState {
  scale: number;
  dragging: boolean;
  lastX: number;
  lastY: number;
  pinchStart: number;
  pinchScale: number;
}

/** Whether a pointer/touch press on the stage should begin panning at `scale`. */
export const shouldStartPan = (
  target: { readonly closest?: (selector: string) => unknown } | EventTarget | null,
  scale: number,
): boolean => {
  if (scale <= 1) return false;
  if (
    target !== null &&
    "closest" in target &&
    typeof target.closest === "function" &&
    target.closest("button, a") !== null
  ) {
    return false;
  }
  return true;
};

const wheelFactor = (deltaY: number): number => {
  const scaled = Math.exp(-deltaY * 0.002);
  return Math.min(ZOOM_FACTOR, Math.max(1 / ZOOM_FACTOR, scaled));
};

const bindStageGestures = (
  node: HTMLElement,
  state: GestureState,
  emit: (message: LightboxMessage) => void,
) => {
  const onWheel = (event: WheelEvent) => {
    if (event.deltaY === 0) return;
    event.preventDefault();
    emit(LightboxMessage.ZoomedBy({ factor: wheelFactor(event.deltaY) }));
  };
  const onPointerDown = (event: PointerEvent) => {
    if (event.pointerType === "touch" || event.button !== 0) return;
    if (!shouldStartPan(event.target, state.scale)) return;
    state.dragging = true;
    state.lastX = event.clientX;
    state.lastY = event.clientY;
    node.setPointerCapture?.(event.pointerId);
  };
  const onPointerMove = (event: PointerEvent) => {
    if (!state.dragging) return;
    const dx = event.clientX - state.lastX;
    const dy = event.clientY - state.lastY;
    state.lastX = event.clientX;
    state.lastY = event.clientY;
    if (dx !== 0 || dy !== 0) emit(LightboxMessage.PannedBy({ dx, dy }));
  };
  const onPointerUp = () => {
    state.dragging = false;
  };
  const onTouchStart = (event: TouchEvent) => {
    if (event.touches.length === 2) {
      state.pinchStart = touchDistance(event.touches);
      state.pinchScale = state.scale;
      state.dragging = false;
    } else if (event.touches.length === 1 && shouldStartPan(event.target, state.scale)) {
      const touch = event.touches[0];
      if (touch === undefined) return;
      state.dragging = true;
      state.lastX = touch.clientX;
      state.lastY = touch.clientY;
    }
  };
  const onTouchMove = (event: TouchEvent) => {
    if (event.touches.length === 2 && state.pinchStart > 0) {
      event.preventDefault();
      const ratio = touchDistance(event.touches) / state.pinchStart;
      emit(LightboxMessage.SetScale({ scale: clampScale(state.pinchScale * ratio) }));
    } else if (event.touches.length === 1 && state.dragging) {
      const touch = event.touches[0];
      if (touch === undefined) return;
      event.preventDefault();
      const dx = touch.clientX - state.lastX;
      const dy = touch.clientY - state.lastY;
      state.lastX = touch.clientX;
      state.lastY = touch.clientY;
      if (dx !== 0 || dy !== 0) emit(LightboxMessage.PannedBy({ dx, dy }));
    }
  };
  const onTouchEnd = () => {
    state.dragging = false;
    state.pinchStart = 0;
  };
  node.addEventListener("wheel", onWheel, { passive: false });
  node.addEventListener("pointerdown", onPointerDown);
  node.addEventListener("pointermove", onPointerMove);
  node.addEventListener("pointerup", onPointerUp);
  node.addEventListener("pointercancel", onPointerUp);
  node.addEventListener("touchstart", onTouchStart, { passive: true });
  node.addEventListener("touchmove", onTouchMove, { passive: false });
  node.addEventListener("touchend", onTouchEnd, { passive: true });
  return () => {
    node.removeEventListener("wheel", onWheel);
    node.removeEventListener("pointerdown", onPointerDown);
    node.removeEventListener("pointermove", onPointerMove);
    node.removeEventListener("pointerup", onPointerUp);
    node.removeEventListener("pointercancel", onPointerUp);
    node.removeEventListener("touchstart", onTouchStart);
    node.removeEventListener("touchmove", onTouchMove);
    node.removeEventListener("touchend", onTouchEnd);
  };
};

/** Wheel zoom, pinch-to-zoom, and drag-to-pan gestures on the lightbox stage. */
const StageGestures = Mount.makeStream(
  "StageGestures",
  { args: { scale: Schema.Number } },
  (node: HTMLElement, initial, changes) => {
    const state: GestureState = {
      scale: initial.scale,
      dragging: false,
      lastX: 0,
      lastY: 0,
      pinchStart: 0,
      pinchScale: initial.scale,
    };
    return Stream.callback<LightboxMessage>((queue) =>
      Effect.acquireRelease(
        Effect.sync(() =>
          bindStageGestures(node, state, (message) => {
            Queue.offerUnsafe(queue, message);
          }),
        ),
        (cleanup) => Effect.sync(cleanup),
      ),
    ).pipe(
      Stream.merge(
        changes.pipe(
          Stream.tap(({ scale }) =>
            Effect.sync(() => {
              state.scale = scale;
            }),
          ),
          Stream.drain,
        ),
      ),
    );
  },
);

const navButton = cn(
  "fixed top-1/2 z-20 flex size-10 -translate-y-1/2 items-center justify-center rounded-full border border-white/10 bg-black/55 text-foreground transition-colors hover:bg-black/80",
);

const pillButton = cn(
  "flex size-8 items-center justify-center rounded-full text-foreground/85 transition-colors hover:bg-white/15 hover:text-foreground disabled:opacity-35",
);

const Controls = (h: H, scale: number, rotation: number) =>
  h.div
    .class(
      cn(
        "fixed bottom-4 left-1/2 z-20 flex -translate-x-1/2 items-center gap-0.5 rounded-full border border-white/15 bg-black/60 px-1.5 py-1 shadow-xl backdrop-blur-md",
      ),
    )
    .children(
      h.button
        .class(pillButton)
        .attrs({ type: "button", "aria-label": "Zoom out", title: "Zoom out (-)" })
        .disabled(scale <= MIN_SCALE)
        .on("click", LightboxMessage.ZoomedBy({ factor: 1 / ZOOM_FACTOR }))
        .children(Icon(h, ZoomOut, "size-4")),
      h.button
        .class(
          cn(
            "min-w-12 rounded-full px-2 py-1 text-center text-xs font-medium text-foreground/85 tabular-nums transition-colors hover:bg-white/15 hover:text-foreground",
          ),
        )
        .attrs({
          type: "button",
          "aria-label": "Reset zoom and rotation",
          title: scale !== 1 || rotation !== 0 ? "Reset view (0)" : "Zoom level",
        })
        .on("click", LightboxMessage.ClickedReset())
        .children(`${Math.round(scale * 100)}%`),
      h.button
        .class(pillButton)
        .attrs({ type: "button", "aria-label": "Zoom in", title: "Zoom in (+)" })
        .disabled(scale >= MAX_SCALE)
        .on("click", LightboxMessage.ZoomedBy({ factor: ZOOM_FACTOR }))
        .children(Icon(h, ZoomIn, "size-4")),
      h.span.class(cn("mx-1 h-4 w-px bg-white/15")),
      h.button
        .class(pillButton)
        .attrs({ type: "button", "aria-label": "Rotate left", title: "Rotate left (L)" })
        .on("click", LightboxMessage.RotatedBy({ degrees: -90 }))
        .children(Icon(h, RotateCcw, "size-4")),
      h.button
        .class(pillButton)
        .attrs({ type: "button", "aria-label": "Rotate right", title: "Rotate right (R)" })
        .on("click", LightboxMessage.RotatedBy({ degrees: 90 }))
        .children(Icon(h, RotateCw, "size-4")),
    );

const transformStyle = (model: LightboxModel) => ({
  transform: `translate3d(${model.panX}px, ${model.panY}px, 0) scale(${model.scale}) rotate(${model.rotation}deg)`,
});

const imageClass = (pendingPreview: boolean, zoomed: boolean) =>
  cn(
    "max-h-[92dvh] max-w-[94vw] rounded-md object-contain shadow-2xl shadow-black/70 transition-transform duration-150 ease-out select-none",
    pendingPreview
      ? "pointer-events-none absolute size-px opacity-0"
      : zoomed
        ? "relative cursor-grab active:cursor-grabbing"
        : "relative cursor-zoom-in",
  );

const view = LightboxDef.fragment((h, model: LightboxModel) => {
  const items = h.props.items;
  const count = items.length;
  const at = clampIndex(model.index, count);
  const current = items[at];
  if (current === undefined) return h.div;
  const many = count > 1;
  const waitingForFull = current.preview !== undefined && model.loaded !== current.src;
  const style = transformStyle(model);
  return h.div
    .class(
      cn(
        "fixed inset-0 z-50 flex items-center justify-center overflow-hidden bg-black/90 backdrop-blur-md",
      ),
    )
    .attrs({ role: "dialog", "aria-modal": "true", "aria-label": current.title || "Image viewer" })
    .children(
      h.div.class(cn("fixed inset-0")).on("click", LightboxMessage.ClickedBackdrop()),
      h.button
        .class(
          cn(
            "fixed top-3 right-3 z-20 flex size-8 items-center justify-center rounded-full border border-white/15 bg-black/55 text-foreground/85 backdrop-blur-sm transition-colors hover:bg-black/80 hover:text-foreground",
          ),
        )
        .attrs({ type: "button", "aria-label": "Close", title: "Close (Esc)" })
        .on("click", LightboxMessage.ClickedClose())
        .children(Icon(h, X, "size-4")),
      many &&
        h.button
          .class(cn(navButton, "left-3 sm:left-5"))
          .attrs({ type: "button", "aria-label": "Previous image", title: "Previous (←)" })
          .on("click", LightboxMessage.ClickedStep({ by: -1 }))
          .children(Icon(h, ChevronLeft, "size-5")),
      h.div
        .class(cn("relative z-10 flex items-center justify-center touch-none"))
        .onMount(StageGestures({ scale: model.scale }))
        .on("dblclick", LightboxMessage.DoubleClickedImage())
        .children(
          waitingForFull &&
            h.img
              .class(
                cn(
                  "max-h-[92dvh] max-w-[94vw] rounded-md object-contain shadow-2xl shadow-black/70 transition-transform duration-150 ease-out select-none",
                ),
              )
              .style(style)
              .attrs({ src: current.preview, alt: current.title, draggable: "false" })
              .key(`preview:${current.preview}`),
          model.failed !== current.src &&
            h.img
              .class(imageClass(waitingForFull, model.scale > 1))
              .style(style)
              .attrs({
                decoding: "async",
                src: current.src,
                alt: current.title,
                draggable: "false",
              })
              .on("load", LightboxMessage.LoadedImage({ src: current.src }))
              .on("error", LightboxMessage.FailedImage({ src: current.src }))
              .key(current.src),
        ),
      many &&
        h.button
          .class(cn(navButton, "right-3 sm:right-5"))
          .attrs({ type: "button", "aria-label": "Next image", title: "Next (→)" })
          .on("click", LightboxMessage.ClickedStep({ by: 1 }))
          .children(Icon(h, ChevronRight, "size-5")),
      Controls(h, model.scale, model.rotation),
    );
});

const keyAction = (key: string, many: boolean): LightboxMessage | undefined => {
  if (key === "Escape") return LightboxMessage.ClickedClose();
  if (many && key === "ArrowLeft") return LightboxMessage.ClickedStep({ by: -1 });
  if (many && key === "ArrowRight") return LightboxMessage.ClickedStep({ by: 1 });
  if (key === "+" || key === "=") return LightboxMessage.ZoomedBy({ factor: ZOOM_FACTOR });
  if (key === "-" || key === "_") return LightboxMessage.ZoomedBy({ factor: 1 / ZOOM_FACTOR });
  if (key === "0") return LightboxMessage.ClickedReset();
  if (key === "r") return LightboxMessage.RotatedBy({ degrees: 90 });
  if (key === "R" || key === "l" || key === "L") return LightboxMessage.RotatedBy({ degrees: -90 });
  return undefined;
};

/**
 * Minimal full-screen image viewer with only a small top-right close button,
 * smooth zoom/pan, and 90-degree rotation.
 */
export const Lightbox = LightboxDef.make({
  init: ($) => ({
    index: clampIndex($.props.initialIndex, $.props.items.length),
    scale: 1,
    rotation: 0,
    panX: 0,
    panY: 0,
    loaded: "",
    failed: "",
  }),
  update: {
    ClickedClose: ($) => $.emit(LightboxEvents.Closed()),
    ClickedBackdrop: ($) => $.emit(LightboxEvents.Closed()),
    ClickedStep: ($, { by }) =>
      $.evolve({
        index: (index) => clampIndex(index + by, $.props.items.length),
        scale: 1,
        rotation: 0,
        panX: 0,
        panY: 0,
      }),
    ZoomedBy: ($, { factor }) => {
      const next = clampScale($.model.scale * factor);
      return $.evolve({
        scale: next,
        ...(next <= 1 ? { panX: 0, panY: 0 } : {}),
      });
    },
    SetScale: ($, { scale }) => {
      const next = clampScale(scale);
      return $.evolve({
        scale: next,
        ...(next <= 1 ? { panX: 0, panY: 0 } : {}),
      });
    },
    RotatedBy: ($, { degrees }) => $.evolve({ rotation: (angle) => angle + degrees }),
    PannedBy: ($, { dx, dy }) =>
      $.evolve({
        panX: (x) => x + dx,
        panY: (y) => y + dy,
      }),
    ClickedReset: ($) => $.evolve({ scale: 1, rotation: 0, panX: 0, panY: 0 }),
    DoubleClickedImage: ($) =>
      $.model.scale > 1 ? $.evolve({ scale: 1, panX: 0, panY: 0 }) : $.evolve({ scale: 2 }),
    LoadedImage: ($, { src }) => $.evolve({ loaded: src }),
    FailedImage: ($, { src }) => $.evolve({ failed: src }),
  },
  subscriptions: ({ props }) => [
    HtmlSubscription.onDocument(
      "keydown",
      ({ key, ctrl, meta, alt }) =>
        ctrl || meta || alt ? undefined : keyAction(key, props.items.length > 1),
      { preventDefault: true },
    ),
  ],
  view,
});
