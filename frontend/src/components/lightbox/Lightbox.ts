import { Mount, UiSchema } from "@effect/ui";
import { Html, HtmlSubscription } from "@effect/ui/html";
import { Schema } from "effect";
import { ChevronLeft, ChevronRight, RotateCw, X } from "lucide";
import { cn } from "../ui/cn.ts";
import { Icon } from "../ui/Icon.ts";
import {
  type Corner,
  normalizeDeltaDeg,
  type OverlayGestureEvent,
  OverlayGestures,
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

/** Stable child key for an open [`Lightbox`], changing when another picture is selected. */
export const lightboxKey = (state: LightboxState): string => {
  const index = clampIndex(state.index, state.items.length);
  const item = state.items[index];
  return `lightbox:${index}:${item?.src ?? ""}`;
};

const InteractionMode = Schema.Literals(["move", "resize", "rotate", "pinch"]);

const LightboxMessage = UiSchema.TaggedEnum({
  ClickedClose: {},
  ClickedStep: { by: Schema.Number },
  MeasuredOverlay: { width: Schema.Number, height: Schema.Number },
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
  PressedResetKey: {},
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
  x: Schema.Number,
  y: Schema.Number,
  scale: Schema.Number,
  rotation: Schema.Number,
  baseWidth: Schema.Number,
  baseHeight: Schema.Number,
  interacting: Schema.NullOr(InteractionMode),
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
  restore: false,
});

const mapGesture = (event: OverlayGestureEvent): LightboxMessage => {
  switch (event._tag) {
    case "Measured":
      return LightboxMessage.MeasuredOverlay({ width: event.width, height: event.height });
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

const frameStyle = (model: LightboxModel) => ({
  transform: `translate3d(calc(-50% + ${model.x}px), calc(-50% + ${model.y}px), 0) rotate(${model.rotation}deg)`,
});

const mediaStyle = (model: LightboxModel) =>
  model.baseWidth > 0 && model.baseHeight > 0
    ? {
        width: `${Math.max(48, Math.round(model.baseWidth * model.scale))}px`,
        height: `${Math.max(48, Math.round(model.baseHeight * model.scale))}px`,
      }
    : {
        maxWidth: `${Math.round(300 * model.scale)}px`,
        maxHeight: `${Math.round(400 * model.scale)}px`,
      };

const angleLabel = (rotation: number): string => {
  const normalized = Math.round(normalizeDeltaDeg(rotation));
  return `${normalized === 0 ? 0 : normalized}°`;
};

const navButton = cn(
  "absolute top-1/2 z-20 flex size-7 -translate-y-1/2 items-center justify-center rounded-full border border-white/15 bg-black/60 text-foreground/90 shadow-md backdrop-blur-sm transition-colors hover:bg-black/85 hover:text-foreground",
);

const CornerHandles = (h: H, model: LightboxModel) =>
  CORNERS.map((corner) =>
    h.div
      .class(
        cn(
          "group/handle absolute z-20 flex size-5 items-center justify-center",
          corner.position,
          resizeCursor(corner.id, model.rotation),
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
            model.interacting === "resize"
              ? "opacity-100"
              : "opacity-75 sm:opacity-0 sm:group-hover/overlay:opacity-100",
          ),
        ),
      ),
  );

const RotateHandle = (h: H, rotation: number, interacting: LightboxModel["interacting"]) =>
  h.div
    .class(cn("absolute -bottom-10 left-1/2 z-20 flex -translate-x-1/2 flex-col items-center"))
    .children(
      h.span.class(cn("h-3 w-px bg-white/25")),
      h.div
        .class(
          cn(
            "flex size-7 items-center justify-center rounded-full border border-white/20 bg-popover/90 text-foreground/85 shadow-lg backdrop-blur-md transition-colors hover:border-primary hover:text-foreground",
            interacting === "rotate"
              ? "cursor-grabbing border-primary text-foreground"
              : "cursor-grab",
          ),
        )
        .attrs({
          role: "slider",
          "aria-label": "Drag to rotate",
          "aria-valuemin": "-180",
          "aria-valuemax": "180",
          "aria-valuenow": String(Math.round(normalizeDeltaDeg(rotation))),
          "data-handle": "rotate",
          title: "Drag to rotate freely (double-click to straighten)",
        })
        .on("dblclick", LightboxMessage.DoubleClickedRotateHandle())
        .children(Icon(h, RotateCw, "size-3.5")),
    );

const imageClass = (pendingPreview: boolean, moving: boolean) =>
  cn(
    "block object-contain select-none",
    pendingPreview
      ? "pointer-events-none absolute size-px opacity-0"
      : moving
        ? "cursor-grabbing"
        : "cursor-grab",
  );

const view = LightboxDef.fragment((h, model: LightboxModel) => {
  const items = h.props.items;
  const count = items.length;
  const at = clampIndex(model.index, count);
  const current = items[at];
  if (current === undefined) return h.div;
  const many = count > 1;
  const waitingForFull = current.preview !== undefined && model.loaded !== current.src;
  const sizeStyle = mediaStyle(model);
  const showAngle = model.interacting === "rotate" || model.interacting === "pinch";
  return h.div
    .class(
      cn(
        "group/overlay fixed top-1/2 left-1/2 z-50 rounded-xl border border-white/15 bg-card/85 shadow-2xl shadow-black/75 ring-1 ring-black/40 touch-none select-none",
      ),
    )
    .style(frameStyle(model))
    .attrs({
      role: "dialog",
      "aria-modal": "false",
      "aria-label": current.title || "Image viewer",
    })
    .onMount(
      OverlayGestures({
        src: current.src,
        x: model.x,
        y: model.y,
        scale: model.scale,
        rotation: model.rotation,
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
          .children(angleLabel(model.rotation)),
      h.button
        .class(
          cn(
            "absolute top-2.5 right-2.5 z-20 flex size-7 items-center justify-center rounded-full border border-white/15 bg-black/60 text-foreground/90 shadow-md backdrop-blur-sm transition-colors hover:bg-black/85 hover:text-foreground",
          ),
        )
        .attrs({
          type: "button",
          "data-action": "close",
          "aria-label": "Close",
          title: "Close (Esc)",
        })
        .on("click", LightboxMessage.ClickedClose())
        .children(Icon(h, X, "size-3.5")),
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
      h.div
        .class(cn("relative overflow-hidden rounded-[11px]"))
        .attr("data-overlay-stage", "true")
        .on("dblclick", LightboxMessage.DoubleClickedImage())
        .children(
          waitingForFull &&
            h.img
              .class(
                cn(
                  "block object-contain select-none",
                  model.interacting === "move" ? "cursor-grabbing" : "cursor-grab",
                ),
              )
              .style(sizeStyle)
              .attrs({ src: current.preview, alt: current.title, draggable: "false" })
              .key(`preview:${current.preview}`),
          model.failed !== current.src &&
            h.img
              .class(imageClass(waitingForFull, model.interacting === "move"))
              .style(sizeStyle)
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
          .class(cn(navButton, "right-2"))
          .attrs({
            type: "button",
            "data-action": "next",
            "aria-label": "Next image",
            title: "Next (→)",
          })
          .on("click", LightboxMessage.ClickedStep({ by: 1 }))
          .children(Icon(h, ChevronRight, "size-4")),
      ...CornerHandles(h, model),
      RotateHandle(h, model.rotation, model.interacting),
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

const isDefaultTransform = (model: LightboxModel): boolean =>
  model.scale === 1 &&
  Math.abs(normalizeDeltaDeg(model.rotation)) <= 0.5 &&
  Math.abs(model.x) <= 2 &&
  Math.abs(model.y) <= 2;

/**
 * Compact floating picture overlay with direct-manipulation drag to move,
 * corner/wheel/pinch resizing, and freehand rotation by drag or two-finger twist.
 */
export const Lightbox = LightboxDef.make({
  init: ($) => ({
    index: clampIndex($.props.initialIndex, $.props.items.length),
    x: 0,
    y: 0,
    scale: 1,
    rotation: 0,
    baseWidth: 0,
    baseHeight: 0,
    interacting: null,
    loaded: "",
    failed: "",
  }),
  update: {
    ClickedClose: ($) => $.emit(LightboxEvents.Closed()),
    ClickedStep: ($, { by }) =>
      $.evolve({
        index: (index) => clampIndex(index + by, $.props.items.length),
        rotation: 0,
        baseWidth: 0,
        baseHeight: 0,
        loaded: "",
        failed: "",
      }),
    MeasuredOverlay: ($, { width, height }) => $.evolve({ baseWidth: width, baseHeight: height }),
    StartedGesture: ($, { mode }) => $.evolve({ interacting: mode }),
    TransformedOverlay: ($, { x, y, scale, rotation }) => $.evolve({ x, y, scale, rotation }),
    EndedGesture: ($) => $.evolve({ interacting: null }),
    DoubleClickedImage: ($) =>
      isDefaultTransform($.model)
        ? $.evolve({ scale: 1.75 })
        : $.evolve({ x: 0, y: 0, scale: 1, rotation: 0 }),
    DoubleClickedRotateHandle: ($) => $.evolve({ rotation: 0 }),
    PressedResetKey: ($) => $.evolve({ x: 0, y: 0, scale: 1, rotation: 0 }),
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
