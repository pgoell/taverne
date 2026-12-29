import { UiSchema } from "@effect/ui";
import { Html, HtmlSubscription } from "@effect/ui/html";
import { Schema } from "effect";
import {
  ChevronLeft,
  ChevronRight,
  ExternalLink,
  MessageCircle,
  Pencil,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide";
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

const LightboxMessage = UiSchema.TaggedEnum({
  ClickedClose: {},
  ClickedBackdrop: {},
  ClickedStep: { by: Schema.Number },
  ClickedToggleZoom: {},
  LoadedImage: { src: Schema.String },
  FailedImage: { src: Schema.String },
});

type H = Html.H<typeof LightboxMessage.Type>;

const LightboxEvents = UiSchema.TaggedEnum({
  Closed: {},
});

const LightboxModel = Schema.Struct({
  index: Schema.Number,
  zoomed: Schema.Boolean,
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

const barButton = cn(
  "inline-flex h-9 items-center gap-1.5 rounded-lg px-2.5 text-sm text-foreground/85 transition-colors hover:bg-white/10 hover:text-foreground",
);

const navButton = cn(
  "fixed top-1/2 z-10 flex size-11 -translate-y-1/2 items-center justify-center rounded-full border border-white/10 bg-black/55 text-foreground transition-colors hover:bg-black/80",
);

const TopBar = (h: H, current: LightboxItem, at: number, count: number, zoomed: boolean) =>
  h.header
    .class(
      cn("flex h-14 shrink-0 items-center gap-2 border-b border-white/10 bg-black/40 px-3 sm:px-5"),
    )
    .children(
      h.div
        .class(cn("min-w-0 flex-1"))
        .children(
          h.div
            .class(cn("flex items-baseline gap-2.5"))
            .children(
              h.h2.class(cn("truncate font-serif text-lg")).children(current.title),
              count > 1 &&
                h.span
                  .class(cn("shrink-0 text-xs text-muted-foreground tabular-nums"))
                  .children(`${at + 1} / ${count}`),
            ),
          current.subtitle !== undefined &&
            current.subtitle !== "" &&
            h.p.class(cn("truncate text-xs text-muted-foreground")).children(current.subtitle),
        ),
      current.chatHref !== undefined &&
        h.a
          .class(barButton)
          .attrs({ href: current.chatHref, title: `Chat with ${current.title}` })
          .children(
            Icon(h, MessageCircle, "size-4"),
            h.span.class(cn("hidden sm:inline")).children("Chat"),
          ),
      current.editHref !== undefined &&
        h.a
          .class(barButton)
          .attrs({ href: current.editHref, title: `Edit ${current.title}` })
          .children(
            Icon(h, Pencil, "size-4"),
            h.span.class(cn("hidden sm:inline")).children("Edit"),
          ),
      h.button
        .class(barButton)
        .attrs({
          type: "button",
          "aria-label": zoomed ? "Fit to screen" : "Zoom in",
          title: zoomed ? "Fit to screen" : "Zoom in",
        })
        .on("click", LightboxMessage.ClickedToggleZoom())
        .children(Icon(h, zoomed ? ZoomOut : ZoomIn, "size-4")),
      h.a
        .class(barButton)
        .attrs({
          href: current.src,
          target: "_blank",
          rel: "noopener noreferrer",
          "aria-label": "Open full image in new tab",
          title: "Open original",
        })
        .children(Icon(h, ExternalLink, "size-4")),
      h.button
        .class(cn(barButton, "px-2"))
        .attrs({ type: "button", "aria-label": "Close", title: "Close (Esc)" })
        .on("click", LightboxMessage.ClickedClose())
        .children(Icon(h, X, "size-5")),
    );

const imageClass = (pendingPreview: boolean, zoomed: boolean) =>
  cn(
    "rounded-lg shadow-2xl shadow-black/70 select-none",
    pendingPreview
      ? "pointer-events-none absolute size-px opacity-0"
      : zoomed
        ? "relative max-w-none cursor-zoom-out"
        : "relative max-h-[calc(100dvh-6.5rem)] max-w-[calc(100vw-2rem)] cursor-zoom-in object-contain sm:max-w-[calc(100vw-8rem)]",
  );

const view = LightboxDef.fragment((h, model: LightboxModel) => {
  const items = h.props.items;
  const count = items.length;
  const at = clampIndex(model.index, count);
  const current = items[at];
  if (current === undefined) return h.div;
  const many = count > 1;
  const waitingForFull = current.preview !== undefined && model.loaded !== current.src;
  return h.div
    .class(cn("fixed inset-0 z-50 flex flex-col bg-black/90 backdrop-blur-md"))
    .attrs({ role: "dialog", "aria-modal": "true", "aria-label": current.title || "Image viewer" })
    .children(
      TopBar(h, current, at, count, model.zoomed),
      h.div
        .class(
          cn(
            "relative flex min-h-0 flex-1 overflow-auto p-4 sm:p-6",
            model.zoomed ? "items-start justify-start" : "items-center justify-center",
          ),
        )
        .children(
          h.div.class(cn("fixed inset-0 top-14")).on("click", LightboxMessage.ClickedBackdrop()),
          many &&
            h.button
              .class(cn(navButton, "left-3 sm:left-5"))
              .attrs({ type: "button", "aria-label": "Previous image", title: "Previous (←)" })
              .on("click", LightboxMessage.ClickedStep({ by: -1 }))
              .children(Icon(h, ChevronLeft, "size-6")),
          h.div
            .class(
              cn(
                "relative z-10 flex items-center justify-center",
                model.zoomed ? "m-auto" : "max-h-full max-w-full",
              ),
            )
            .on("click", LightboxMessage.ClickedToggleZoom())
            .children(
              waitingForFull &&
                h.img
                  .class(
                    cn(
                      "max-h-[calc(100dvh-6.5rem)] max-w-[calc(100vw-2rem)] rounded-lg object-contain shadow-2xl shadow-black/70 select-none sm:max-w-[calc(100vw-8rem)]",
                    ),
                  )
                  .attrs({ src: current.preview, alt: current.title })
                  .key(`preview:${current.preview}`),
              model.failed !== current.src &&
                h.img
                  .class(imageClass(waitingForFull, model.zoomed))
                  .attrs({ decoding: "async", src: current.src, alt: current.title })
                  .on("load", LightboxMessage.LoadedImage({ src: current.src }))
                  .on("error", LightboxMessage.FailedImage({ src: current.src }))
                  .key(current.src),
            ),
          many &&
            h.button
              .class(cn(navButton, "right-3 sm:right-5"))
              .attrs({ type: "button", "aria-label": "Next image", title: "Next (→)" })
              .on("click", LightboxMessage.ClickedStep({ by: 1 }))
              .children(Icon(h, ChevronRight, "size-6")),
        ),
    );
});

/**
 * Full-screen viewer for character portraits, persona pictures and chat images,
 * with instant cached preview, keyboard navigation and 1:1 zoom.
 */
export const Lightbox = LightboxDef.make({
  init: ($) => ({
    index: clampIndex($.props.initialIndex, $.props.items.length),
    zoomed: false,
    loaded: "",
    failed: "",
  }),
  update: {
    ClickedClose: ($) => $.emit(LightboxEvents.Closed()),
    ClickedBackdrop: ($) => $.emit(LightboxEvents.Closed()),
    ClickedStep: ($, { by }) =>
      $.evolve({
        index: (index) => clampIndex(index + by, $.props.items.length),
        zoomed: false,
      }),
    ClickedToggleZoom: ($) => $.evolve({ zoomed: (zoomed) => !zoomed }),
    LoadedImage: ($, { src }) => $.evolve({ loaded: src }),
    FailedImage: ($, { src }) => $.evolve({ failed: src }),
  },
  subscriptions: ({ props }) => [
    HtmlSubscription.onDocument(
      "keydown",
      ({ key }) => {
        if (key === "Escape") return LightboxMessage.ClickedClose();
        if (props.items.length > 1 && key === "ArrowLeft")
          return LightboxMessage.ClickedStep({ by: -1 });
        if (props.items.length > 1 && key === "ArrowRight")
          return LightboxMessage.ClickedStep({ by: 1 });
        return undefined;
      },
      { preventDefault: true },
    ),
  ],
  view,
});
