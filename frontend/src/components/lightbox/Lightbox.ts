import { Mount, UiSchema } from "@effect/ui";
import { Html, HtmlSubscription } from "@effect/ui/html";
import { Schema } from "effect";
import { ChevronLeft, ChevronRight, Maximize2, Minimize2, RotateCw, X } from "lucide";
import { cn } from "../ui/cn.ts";
import { Icon } from "../ui/Icon.ts";
import {
  type Corner,
  DEFAULT_MAX_HEIGHT,
  DEFAULT_MAX_WIDTH,
  normalizeDeltaDeg,
  type OverlayGestureEvent,
  OverlayGestures,
  type OverlayTransform,
  resizeCursor,
} from "./gestures.ts";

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

const clampIndex = (index: number, count: number): number =>
  count <= 0 ? 0 : ((index % count) + count) % count;

const ZERO_TRANSFORM: OverlayTransform = { x: 0, y: 0, scale: 1, rotation: 0 };

const itemKey = (items: ReadonlyArray<LightboxItem>, index: number): string => {
  const at = clampIndex(index, items.length);
  return `${at}:${items[at]?.src ?? ""}`;
};

/** Stable child key for an open [`Lightbox`], matching its controlled `index` and item `src`. */
export const lightboxKey = (state: LightboxState): string =>
  `lightbox:${itemKey(state.items, state.index)}`;

const InteractionMode = Schema.Literals(["move", "resize", "rotate", "pinch"]);

const MeasuredBox = Schema.Struct({
  src: Schema.String,
  width: Schema.Number,
  height: Schema.Number,
});

const LightboxMessage = UiSchema.TaggedEnum({
  ClickedClose: {},
  ClickedStep: { by: Schema.Number },
  ClickedToggleFullView: {},
  MeasuredOverlay: { src: Schema.String, width: Schema.Number, height: Schema.Number },
  StartedGesture: { mode: InteractionMode },
  TransformedOverlay: {
    x: Schema.Number,
    y: Schema.Number,
    scale: Schema.Number,
    rotation: Schema.Number,
  },
  EndedGesture: {},
  DoubleClickedImage: {},
  DoubleClickedRotateHandle: {},
  PressedRotateKey: { degrees: Schema.Number },
  PressedResetKey: {},
  LoadedImage: { src: Schema.String },
  FailedImage: { src: Schema.String },
});
type LightboxMessage = typeof LightboxMessage.Type;

type H = Html.H<LightboxMessage>;

const LightboxEvents = UiSchema.TaggedEnum({
  Closed: {},
  RequestedIndex: { index: Schema.Number },
});

const LightboxModel = Schema.Struct({
  transformFor: Schema.String,
  x: Schema.Number,
  y: Schema.Number,
  scale: Schema.Number,
  rotation: Schema.Number,
  measured: Schema.NullOr(MeasuredBox),
  fullView: Schema.Boolean,
  fullViewFor: Schema.String,
  fullViewManual: Schema.Boolean,
  interacting: Schema.NullOr(InteractionMode),
  loaded: Schema.String,
  failed: Schema.String,
});
type LightboxModel = typeof LightboxModel.Type;

const LightboxDef = Html.component({
  name: "Lightbox",
  props: Schema.Struct({
    items: Schema.Array(LightboxItem),
    index: Schema.Number,
  }),
  model: LightboxModel,
  message: LightboxMessage,
  events: LightboxEvents,
  restore: false,
});

const activeTransform = (model: LightboxModel, key: string): OverlayTransform =>
  model.transformFor === key
    ? { x: model.x, y: model.y, scale: model.scale, rotation: model.rotation }
    : ZERO_TRANSFORM;

const mapGesture = (event: OverlayGestureEvent): LightboxMessage => {
  switch (event._tag) {
    case "Measured":
      return LightboxMessage.MeasuredOverlay({
        src: event.src,
        width: event.width,
        height: event.height,
      });
    case "Started":
      return LightboxMessage.StartedGesture({ mode: event.mode });
    case "Transformed":
      return LightboxMessage.TransformedOverlay(event.transform);
    case "Ended":
      return LightboxMessage.EndedGesture();
  }
};

const CORNERS: ReadonlyArray<{ readonly id: Corner; readonly position: string }> = [
  { id: "nw", position: "-top-2.5 -left-2.5" },
  { id: "ne", position: "-top-2.5 -right-2.5" },
  { id: "sw", position: "-bottom-2.5 -left-2.5" },
  { id: "se", position: "-bottom-2.5 -right-2.5" },
];

const KEYBOARD_ROTATE_STEP = 15;

const frameStyle = (transform: OverlayTransform) => ({
  transform: `translate3d(calc(-50% + ${transform.x}px), calc(-50% + ${transform.y}px), 0) rotate(${transform.rotation}deg)`,
});

const mediaStyle = (model: LightboxModel, src: string, scale: number) =>
  model.measured !== null && model.measured.src === src
    ? {
        width: `${Math.max(48, Math.round(model.measured.width * scale))}px`,
        height: `${Math.max(48, Math.round(model.measured.height * scale))}px`,
      }
    : {
        maxWidth: `${Math.round(DEFAULT_MAX_WIDTH * scale)}px`,
        maxHeight: `${Math.round(DEFAULT_MAX_HEIGHT * scale)}px`,
      };

const angleLabel = (rotation: number): string => {
  const normalized = Math.round(normalizeDeltaDeg(rotation));
  return `${normalized === 0 ? 0 : normalized}°`;
};

const TALL_VIEW_RATIO = 1.65;

const navButton = cn(
  "absolute top-1/2 z-20 flex size-10 -translate-y-1/2 items-center justify-center rounded-full border border-white/15 bg-black/65 text-foreground/90 shadow-md backdrop-blur-sm transition-colors hover:bg-black/85 hover:text-foreground sm:size-8",
);

const topButton = cn(
  "flex size-10 items-center justify-center rounded-full border border-white/15 bg-black/65 text-foreground/90 shadow-md backdrop-blur-sm transition-colors hover:bg-black/85 hover:text-foreground sm:size-8",
);

const CornerHandles = (h: H, rotation: number, interacting: LightboxModel["interacting"]) =>
  CORNERS.map((corner) =>
    h.div
      .class(
        cn(
          "group/handle absolute z-20 hidden size-5 items-center justify-center pointer-fine:flex",
          corner.position,
          resizeCursor(corner.id, rotation),
        ),
      )
      .attrs({
        "data-handle": corner.id,
        title: "Drag corner to resize",
      })
      .children(
        h.span.class(
          cn(
            "size-2.5 rounded-full border border-white/60 bg-popover shadow-sm transition-all group-hover/handle:scale-125 group-hover/handle:border-primary group-hover/handle:bg-primary",
            interacting === "resize"
              ? "opacity-100"
              : "opacity-75 sm:opacity-0 sm:group-hover/overlay:opacity-100",
          ),
        ),
      ),
  );

const rotateKeyAction = (key: string): LightboxMessage | undefined => {
  if (key === "ArrowLeft" || key === "ArrowDown") {
    return LightboxMessage.PressedRotateKey({ degrees: -KEYBOARD_ROTATE_STEP });
  }
  if (key === "ArrowRight" || key === "ArrowUp") {
    return LightboxMessage.PressedRotateKey({ degrees: KEYBOARD_ROTATE_STEP });
  }
  if (key === "Home" || key === "0") {
    return LightboxMessage.DoubleClickedRotateHandle();
  }
  return undefined;
};

const RotateHandle = (h: H, rotation: number, interacting: LightboxModel["interacting"]) =>
  h.div
    .class(
      cn(
        "absolute -bottom-10 left-1/2 z-20 hidden -translate-x-1/2 flex-col items-center pointer-fine:flex",
      ),
    )
    .children(
      h.span.class(cn("h-3 w-px bg-white/25")),
      h.div
        .class(
          cn(
            "flex size-7 items-center justify-center rounded-full border border-white/20 bg-popover/90 text-foreground/85 shadow-lg backdrop-blur-md transition-colors hover:border-primary hover:text-foreground focus-visible:border-primary focus-visible:outline-none",
            interacting === "rotate"
              ? "cursor-grabbing border-primary text-foreground"
              : "cursor-grab",
          ),
        )
        .attrs({
          role: "slider",
          tabindex: "0",
          "aria-label": "Drag to rotate",
          "aria-valuemin": "-180",
          "aria-valuemax": "180",
          "aria-valuenow": String(Math.round(normalizeDeltaDeg(rotation))),
          "data-handle": "rotate",
          title: "Drag to rotate freely (double-click to straighten)",
        })
        .on("dblclick", LightboxMessage.DoubleClickedRotateHandle())
        .on("keydown", ({ key }) => rotateKeyAction(key), { preventDefault: true })
        .children(Icon(h, RotateCw, "size-3.5")),
    );

const imageClass = (pendingPreview: boolean, moving: boolean, fullView: boolean) => {
  if (pendingPreview) return cn("pointer-events-none absolute block size-px opacity-0 select-none");
  if (fullView) return cn("block h-auto w-full object-contain select-none");
  return cn("block object-contain select-none", moving ? "cursor-grabbing" : "cursor-grab");
};

const TopControls = (h: H, fullView: boolean) =>
  h.div.class(cn("absolute top-2.5 right-2.5 z-20 flex items-center gap-1.5")).children(
    h.button
      .class(topButton)
      .attrs({
        type: "button",
        "data-action": "toggle-full",
        "aria-label": fullView ? "Compact view" : "Full view",
        title: fullView ? "Compact floating view" : "Full scrollable view",
      })
      .on("click", LightboxMessage.ClickedToggleFullView())
      .children(Icon(h, fullView ? Minimize2 : Maximize2, "size-4 sm:size-3.5")),
    h.button
      .class(topButton)
      .attrs({
        type: "button",
        "data-action": "close",
        "aria-label": "Close",
        title: "Close (Esc)",
      })
      .on("click", LightboxMessage.ClickedClose())
      .children(Icon(h, X, "size-4 sm:size-3.5")),
  );

const Stage = (
  h: H,
  current: LightboxItem,
  model: LightboxModel,
  sizeStyle: Record<string, string>,
  fullView: boolean,
) => {
  const waitingForFull = current.preview !== undefined && model.loaded !== current.src;
  const moving = model.interacting === "move";
  return h.div
    .class(
      cn(
        "relative rounded-[11px]",
        fullView
          ? "max-h-[86dvh] overflow-y-auto overscroll-contain scrollbar-none"
          : "overflow-hidden",
      ),
    )
    .attr("data-overlay-stage", "true")
    .on("dblclick", LightboxMessage.DoubleClickedImage())
    .children(
      waitingForFull &&
        h.img
          .class(imageClass(false, moving, fullView))
          .style(sizeStyle)
          .attrs({
            src: current.preview,
            alt: current.title,
            draggable: "false",
          })
          .key(`preview:${current.preview}`),
      model.failed !== current.src &&
        h.img
          .class(imageClass(waitingForFull, moving, fullView))
          .style(sizeStyle)
          .attrs({
            decoding: "async",
            src: current.src,
            alt: current.title,
            draggable: "false",
            "data-overlay-src": current.src,
          })
          .on("load", LightboxMessage.LoadedImage({ src: current.src }))
          .on("error", LightboxMessage.FailedImage({ src: current.src }))
          .key(current.src),
    );
};

const view = LightboxDef.fragment((h, model: LightboxModel) => {
  const items = h.props.items;
  const count = items.length;
  const at = clampIndex(h.props.index, count);
  const current = items[at];
  if (current === undefined) return h.div;
  const many = count > 1;
  const key = `${at}:${current.src}`;
  const transform = activeTransform(model, key);
  const fullView = model.fullViewFor === current.src && model.fullView;
  const sizeStyle = fullView ? {} : mediaStyle(model, current.src, transform.scale);
  const showAngle = !fullView && (model.interacting === "rotate" || model.interacting === "pinch");
  const dialog = h.div
    .key("lightbox-dialog")
    .class(
      cn(
        "group/overlay fixed top-1/2 left-1/2 z-50 rounded-xl border border-white/15 bg-card/85 shadow-2xl shadow-black/75 ring-1 ring-black/40 select-none",
        fullView
          ? "w-[min(92vw,34rem)] -translate-x-1/2 -translate-y-1/2 touch-pan-y"
          : "touch-none",
      ),
    )
    .style(fullView ? {} : frameStyle(transform))
    .attrs({
      role: "dialog",
      "aria-modal": "false",
      "aria-label": current.title || "Image viewer",
      "data-scroll-view": fullView ? "true" : "false",
    })
    .onMount(
      OverlayGestures({
        src: current.src,
        x: transform.x,
        y: transform.y,
        scale: transform.scale,
        rotation: transform.rotation,
      }).pipe(Mount.map(mapGesture)),
    )
    .children(
      showAngle &&
        h.span
          .class(
            cn(
              "pointer-events-none absolute -top-9 left-1/2 z-20 -translate-x-1/2 rounded-full border border-white/15 bg-black/75 px-2.5 py-0.5 text-xs font-medium text-foreground tabular-nums shadow-md backdrop-blur-sm",
            ),
          )
          .children(angleLabel(transform.rotation)),
      TopControls(h, fullView),
      many &&
        h.button
          .class(cn(navButton, "left-2"))
          .attrs({
            type: "button",
            "data-action": "prev",
            "aria-label": "Previous image",
            title: "Previous (←)",
          })
          .on("click", LightboxMessage.ClickedStep({ by: -1 }))
          .children(Icon(h, ChevronLeft, "size-4")),
      Stage(h, current, model, sizeStyle, fullView),
      many &&
        h.button
          .class(cn(navButton, "right-2"))
          .attrs({
            type: "button",
            "data-action": "next",
            "aria-label": "Next image",
            title: "Next (→)",
          })
          .on("click", LightboxMessage.ClickedStep({ by: 1 }))
          .children(Icon(h, ChevronRight, "size-4")),
      ...(!fullView ? CornerHandles(h, transform.rotation, model.interacting) : []),
      !fullView && RotateHandle(h, transform.rotation, model.interacting),
    );
  return h.div
    .class(cn("contents"))
    .children(
      fullView &&
        h.div
          .class(cn("fixed inset-0 z-40 bg-black/60 backdrop-blur-xs"))
          .attr("data-action", "backdrop")
          .on("click", LightboxMessage.ClickedClose()),
      dialog,
    );
});

const keyAction = (key: string, many: boolean, editable: boolean): LightboxMessage | undefined => {
  if (key === "Escape") return LightboxMessage.ClickedClose();
  if (editable) return undefined;
  if (many && key === "ArrowLeft") return LightboxMessage.ClickedStep({ by: -1 });
  if (many && key === "ArrowRight") return LightboxMessage.ClickedStep({ by: 1 });
  if (key === "0") return LightboxMessage.PressedResetKey();
  return undefined;
};

const isDefaultTransform = (transform: OverlayTransform): boolean =>
  transform.scale === 1 &&
  Math.abs(normalizeDeltaDeg(transform.rotation)) <= 0.5 &&
  Math.abs(transform.x) <= 2 &&
  Math.abs(transform.y) <= 2;

/**
 * Compact floating picture overlay with direct-manipulation drag to move,
 * corner/wheel/pinch resizing, and freehand rotation by drag or two-finger twist.
 */
export const Lightbox = LightboxDef.make({
  init: ($) => ({
    transformFor: itemKey($.props.items, $.props.index),
    x: 0,
    y: 0,
    scale: 1,
    rotation: 0,
    measured: null,
    fullView: false,
    fullViewFor: "",
    fullViewManual: false,
    interacting: null,
    loaded: "",
    failed: "",
  }),
  update: {
    ClickedClose: ($) => $.emit(LightboxEvents.Closed()),
    ClickedStep: ($, { by }) => {
      const next = clampIndex($.props.index + by, $.props.items.length);
      return $.evolve({
        transformFor: "",
        fullView: false,
        fullViewFor: "",
        fullViewManual: false,
        ...ZERO_TRANSFORM,
      }).emit(LightboxEvents.RequestedIndex({ index: next }));
    },
    ClickedToggleFullView: ($) => {
      const currentSrc = $.props.items[clampIndex($.props.index, $.props.items.length)]?.src ?? "";
      const active = $.model.fullViewFor === currentSrc && $.model.fullView;
      return $.evolve({
        fullView: !active,
        fullViewFor: currentSrc,
        fullViewManual: true,
        transformFor: "",
        ...ZERO_TRANSFORM,
      });
    },
    MeasuredOverlay: ($, { src, width, height }) =>
      $.evolve({
        measured: { src, width, height },
        ...($.model.fullViewFor === src && $.model.fullViewManual
          ? {}
          : {
              fullView: width > 0 && height / width > TALL_VIEW_RATIO,
              fullViewFor: src,
              fullViewManual: false,
            }),
      }),
    StartedGesture: ($, { mode }) => $.evolve({ interacting: mode }),
    TransformedOverlay: ($, { x, y, scale, rotation }) =>
      $.evolve({
        transformFor: itemKey($.props.items, $.props.index),
        x,
        y,
        scale,
        rotation,
      }),
    EndedGesture: ($) => $.evolve({ interacting: null }),
    DoubleClickedImage: ($) => {
      const key = itemKey($.props.items, $.props.index);
      const current = activeTransform($.model, key);
      return isDefaultTransform(current)
        ? $.evolve({ transformFor: key, ...ZERO_TRANSFORM, scale: 1.75 })
        : $.evolve({ transformFor: key, ...ZERO_TRANSFORM });
    },
    DoubleClickedRotateHandle: ($) => {
      const key = itemKey($.props.items, $.props.index);
      const current = activeTransform($.model, key);
      return $.evolve({ transformFor: key, ...current, rotation: 0 });
    },
    PressedRotateKey: ($, { degrees }) => {
      const key = itemKey($.props.items, $.props.index);
      const current = activeTransform($.model, key);
      return $.evolve({ transformFor: key, ...current, rotation: current.rotation + degrees });
    },
    PressedResetKey: ($) =>
      $.evolve({
        transformFor: itemKey($.props.items, $.props.index),
        ...ZERO_TRANSFORM,
      }),
    LoadedImage: ($, { src }) => $.evolve({ loaded: src }),
    FailedImage: ($, { src }) => $.evolve({ failed: src }),
  },
  subscriptions: ({ props }) => [
    HtmlSubscription.onDocument(
      "keydown",
      ({ key, editable, ctrl, meta, alt, defaultPrevented }) =>
        defaultPrevented || ctrl || meta || alt
          ? undefined
          : keyAction(key, props.items.length > 1, editable),
      { preventDefault: true },
    ),
  ],
  view,
});
