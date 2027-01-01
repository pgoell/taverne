import { Component, Mount } from "@effect/ui";
import type { Html } from "@effect/ui/html";
import { Effect } from "effect";
import { ChevronDown, ChevronUp, Pencil, Sparkles, Star } from "lucide";
import type { Characters_Entry, Discover_DeckFilter } from "../../../api/generated.ts";
import { portraitUrl } from "../../../api/Taverne.ts";
import { ago } from "../../../components/ago/ago.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import type { MediaPolicy } from "../../../queries/settings/media/ReadExternalMedia.ts";
import { AppRoute } from "../../../routes.ts";
import { Prose, render } from "../../chat/messages/prose/Prose.ts";
import { type Chip, chipStyle } from "../tagChips.ts";
import { EmptyDeck } from "./DeckControls.ts";
import {
  type CardDetails,
  cardMotionStyle,
  type DragState,
  dragPreview,
  peekMotionStyle,
  type QueueItem,
  type SwipeExit,
  type SwipeOutcome,
  zeroDrag,
} from "./deck.ts";
import { type CardGestureEvent, CardGestures } from "./gestures.ts";

const Stamp = <M>(h: Html.H<M>, outcome: SwipeOutcome, strength: number) => {
  if (outcome === null || strength <= 0) return false;
  const label = outcome === "pass" ? "NOPE" : outcome === "chat" ? "CHAT" : "FAVOURITE";
  const tone =
    outcome === "pass"
      ? "top-6 right-5 rotate-12 border-destructive text-destructive bg-background/80"
      : outcome === "chat"
        ? "top-6 left-5 -rotate-12 border-positive text-positive bg-background/80"
        : "bottom-8 left-1/2 -translate-x-1/2 border-dialogue text-dialogue bg-background/85";
  return h.span
    .class(
      cn(
        "pointer-events-none absolute z-20 rounded-lg border-2 px-3 py-1 text-lg font-bold tracking-widest uppercase shadow-lg backdrop-blur-sm",
        tone,
      ),
    )
    .style({ opacity: String(Math.min(1, strength)) })
    .children(label);
};

const DetailSection = <M>(
  h: Html.H<M>,
  heading: string,
  text: string,
  media: MediaPolicy,
  scope: string,
) =>
  text === ""
    ? false
    : h.section
        .class(cn("space-y-1"))
        .children(
          h.h3
            .class(cn("text-[11px] font-semibold tracking-wider text-muted-foreground uppercase"))
            .children(heading),
          Prose(
            h,
            render(text, media, scope),
            "min-w-0 text-sm leading-relaxed text-foreground/90",
          ),
        );

interface DisplayTag {
  readonly name: string;
  readonly style: Record<string, string>;
  readonly ai: boolean;
}

const collectDisplayTags = (
  chips: ReadonlyArray<Chip>,
  aiTags: ReadonlyArray<string>,
  rawTags: ReadonlyArray<string>,
): ReadonlyArray<DisplayTag> => {
  const seen = new Set<string>();
  const items: Array<DisplayTag> = [];
  const add = (name: string, style: Record<string, string>, ai: boolean) => {
    const trimmed = name.trim();
    const key = trimmed.toLowerCase();
    if (key === "" || seen.has(key)) return;
    seen.add(key);
    items.push({ name: trimmed, style, ai });
  };
  for (const chip of chips) add(chip.name, chipStyle(chip), false);
  for (const tag of aiTags) add(tag, {}, true);
  if (items.length === 0) {
    for (const tag of rawTags) add(tag, {}, false);
  }
  return items;
};

const TagList = <M>(
  h: Html.H<M>,
  chips: ReadonlyArray<Chip>,
  aiTags: ReadonlyArray<string>,
  rawTags: ReadonlyArray<string>,
) => {
  const items = collectDisplayTags(chips, aiTags, rawTags);
  if (items.length === 0) return false;
  return h.div.class(cn("flex flex-wrap gap-1.5")).children(
    ...items.map((item) =>
      h.span
        .class(
          cn(
            "rounded-full border border-white/10 bg-muted/80 px-2.5 py-0.5 text-xs text-foreground/90",
            item.ai && "border-primary/30 bg-primary/15 text-foreground",
          ),
        )
        .style(item.style)
        .children(item.name),
    ),
  );
};

const proseScope = (stem: string, section: string): string =>
  `discover-${section}-${stem.replace(/[^a-zA-Z0-9_-]/g, "_")}`;

/** Resolved data needed to render a card slot (either active on top or peeking underneath). */
export interface CardSlot {
  readonly card: Characters_Entry;
  readonly meta: QueueItem;
  readonly chips: ReadonlyArray<Chip>;
  readonly details: CardDetails | undefined;
  readonly loadingDetails: boolean;
  readonly media: MediaPolicy;
  readonly lastChatTime: number | null | undefined;
}

/** Scrollable portrait + details card for a character in the Discover stack. */
export const SwipeCardBody = <M>(
  h: Html.H<M>,
  options: {
    readonly card: Characters_Entry;
    readonly chips: ReadonlyArray<Chip>;
    readonly reason: string;
    readonly aiTags: ReadonlyArray<string>;
    readonly aiSummary: string;
    readonly details: CardDetails | undefined;
    readonly loadingDetails: boolean;
    readonly media: MediaPolicy;
    readonly lastChatTime: number | null | undefined;
    readonly drag: DragState;
    readonly exiting: SwipeExit | null;
    readonly onInspectImage: M;
  },
) => {
  const { card, chips, reason, aiTags, aiSummary, details, loadingDetails, media, lastChatTime } =
    options;
  const metaParts = [
    details?.creator ? `by ${details.creator}` : "",
    details?.version ? `v${details.version}` : "",
    lastChatTime !== undefined && lastChatTime !== null ? `Chatted ${ago(lastChatTime)}` : "New",
  ].filter((part) => part !== "");
  const hasDetails =
    details !== undefined &&
    (details.description !== "" ||
      details.personality !== "" ||
      details.scenario !== "" ||
      details.firstMes !== "" ||
      details.creatorNotes !== "");

  return h.div.class(cn("relative flex min-h-full flex-col")).children(
    h.div
      .class(
        cn(
          "relative aspect-[4/5] max-h-[50dvh] w-full shrink-0 overflow-hidden bg-black/30 sm:max-h-none",
        ),
      )
      .children(
        h.img.class(cn("size-full select-none object-cover object-top")).attrs({
          loading: "eager",
          decoding: "async",
          src: portraitUrl(card.stem, card.modified),
          alt: card.name,
          draggable: "false",
        }),
        h.button
          .class(
            cn(
              "absolute inset-0 cursor-zoom-in focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/70",
            ),
          )
          .attrs({
            type: "button",
            "aria-label": `View full image of ${card.name}`,
          })
          .on("click", options.onInspectImage),
        card.fav &&
          h.span
            .class(
              cn(
                "pointer-events-none absolute top-3 right-3 flex size-8 items-center justify-center rounded-full bg-black/55 text-dialogue backdrop-blur-sm",
              ),
            )
            .attr("aria-label", "Favourite")
            .children(Icon(h, Star, "size-4 fill-current")),
        h.div
          .class(
            cn(
              "pointer-events-none absolute inset-x-0 bottom-0 bg-linear-to-t from-background via-background/75 to-transparent px-4 pt-16 pb-3",
            ),
          )
          .children(
            h.h2
              .class(cn("line-clamp-2 break-words font-serif text-2xl leading-tight sm:text-3xl"))
              .children(card.name),
            h.div
              .class(
                cn("mt-1 flex items-center justify-between gap-2 text-xs text-muted-foreground"),
              )
              .children(
                h.span.class(cn("truncate")).children(metaParts.join(" - ")),
                h.span
                  .class(cn("inline-flex shrink-0 items-center gap-1 text-foreground/75"))
                  .children("Details", Icon(h, ChevronDown, "size-3.5")),
              ),
          ),
      ),
    h.div.class(cn("flex flex-col gap-4 bg-background/95 px-4 pt-2 pb-6")).children(
      reason !== "" &&
        h.div
          .class(
            cn(
              "inline-flex w-fit max-w-full items-center gap-1.5 rounded-full border border-primary/25 bg-primary/10 px-2.5 py-0.5 text-[11px] font-medium text-primary",
            ),
          )
          .children(
            Icon(h, Sparkles, "size-3 shrink-0"),
            h.span.class(cn("truncate")).children(reason),
          ),
      aiSummary !== "" &&
        h.p.class(cn("text-sm leading-snug text-foreground/95")).children(aiSummary),
      TagList(h, chips, aiTags, card.tags),
      loadingDetails &&
        h.p.class(cn("text-xs text-muted-foreground")).children("Loading character details…"),
      details !== undefined &&
        h.div
          .class(cn("flex flex-col gap-4"))
          .children(
            DetailSection(
              h,
              "Creator notes",
              details.creatorNotes,
              media,
              proseScope(card.stem, "notes"),
            ),
            DetailSection(
              h,
              "Description",
              details.description,
              media,
              proseScope(card.stem, "desc"),
            ),
            DetailSection(
              h,
              "Personality",
              details.personality,
              media,
              proseScope(card.stem, "pers"),
            ),
            DetailSection(h, "Scenario", details.scenario, media, proseScope(card.stem, "scen")),
            details.firstMes !== "" &&
              h.section
                .class(cn("space-y-1"))
                .children(
                  h.h3
                    .class(
                      cn(
                        "text-[11px] font-semibold tracking-wider text-muted-foreground uppercase",
                      ),
                    )
                    .children("First message"),
                  h.blockquote
                    .class(cn("rounded-lg border border-border bg-muted/40 px-3 py-2.5"))
                    .children(
                      Prose(
                        h,
                        render(details.firstMes, media, proseScope(card.stem, "first")),
                        "min-w-0 text-sm leading-relaxed text-foreground/90",
                      ),
                    ),
                ),
            !hasDetails &&
              h.p
                .class(cn("text-xs text-muted-foreground"))
                .children("This card has no written description yet."),
          ),
      h.div
        .class(cn("flex items-center justify-between border-t border-border pt-3 text-xs"))
        .children(
          h.a
            .class(
              cn(
                "inline-flex min-h-9 items-center gap-1.5 rounded-md px-2 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
              ),
            )
            .attr("href", AppRoute.print(AppRoute.Character({ params: { card: card.stem } })))
            .children(Icon(h, Pencil, "size-3.5"), "Open full editor"),
          h.span
            .class(
              cn(
                "hidden touch-none select-none items-center gap-1 rounded-full bg-muted/70 px-2.5 py-1 text-[11px] text-muted-foreground pointer-fine:inline-flex",
              ),
            )
            .attr("data-swipe-up", "true")
            .children(Icon(h, ChevronUp, "size-3"), "Swipe up to favourite"),
        ),
    ),
  );
};

const ResetPeekScroll = Mount.make("ResetPeekScroll", {}, (node: HTMLElement) =>
  Effect.sync(() => {
    node.scrollTop = 0;
    return Component.noop;
  }),
);

type DeckCardOptions<M> =
  | {
      readonly slot: CardSlot;
      readonly role: "peek";
      readonly promoting: boolean;
      readonly onInspectImage: M;
    }
  | {
      readonly slot: CardSlot;
      readonly role: "active";
      readonly drag: DragState;
      readonly exiting: SwipeExit | null;
      readonly enteringUndo: boolean;
      readonly onScroll: M;
      readonly onGesture: (event: CardGestureEvent) => M;
      readonly onInspectImage: M;
    };

const DeckCard = <M>(h: Html.H<M>, options: DeckCardOptions<M>) => {
  const { slot } = options;
  const isPeek = options.role === "peek";
  const base = h.article
    .key(slot.card.stem)
    .class(
      cn(
        "absolute inset-0 touch-pan-y overflow-y-auto overscroll-contain rounded-2xl border border-border bg-background shadow-2xl shadow-black/50 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden",
        isPeek ? "pointer-events-none z-0 select-none" : "z-10",
        (isPeek || !options.drag.active) && "transition-[transform,opacity] duration-200 ease-out",
        !isPeek && options.exiting !== null && "pointer-events-none",
        !isPeek && options.enteringUndo && "discover-undo-in",
      ),
    )
    .style(
      isPeek ? peekMotionStyle(options.promoting) : cardMotionStyle(options.drag, options.exiting),
    );

  const article = isPeek
    ? base.attrs({ "aria-hidden": "true", inert: "" }).onMount(ResetPeekScroll())
    : base
        .on("scroll", options.onScroll)
        .onMount(CardGestures().pipe(Mount.map(options.onGesture)));

  const preview = isPeek
    ? { outcome: null as SwipeOutcome, strength: 0 }
    : options.exiting !== null
      ? { outcome: options.exiting.outcome, strength: 1 }
      : dragPreview(options.drag.dx, options.drag.dy, options.drag.allowUp);
  return article.children(
    h.div
      .class(cn("pointer-events-none sticky top-0 z-20 h-0 overflow-visible"))
      .children(Stamp(h, preview.outcome, preview.strength)),
    SwipeCardBody(h, {
      card: slot.card,
      chips: slot.chips,
      reason: slot.meta.reason,
      aiTags: slot.meta.ai_tags,
      aiSummary: slot.meta.summary,
      details: slot.details,
      loadingDetails: slot.loadingDetails,
      media: slot.media,
      lastChatTime: slot.lastChatTime,
      drag: isPeek ? zeroDrag : options.drag,
      exiting: isPeek ? null : options.exiting,
      onInspectImage: options.onInspectImage,
    }),
    isPeek &&
      h.div.class(
        cn(
          "pointer-events-none absolute inset-0 z-20 bg-background/45 transition-opacity duration-200",
          options.promoting && "opacity-0",
        ),
      ),
  );
};

/** Renders loading state, empty deck, or the draggable active card stacked over its peek card. */
export const CardStage = <M>(
  h: Html.H<M>,
  options: {
    readonly loaded: boolean;
    readonly failed: boolean;
    readonly total: number;
    readonly filter: Discover_DeckFilter;
    readonly active: CardSlot | undefined;
    readonly next: CardSlot | undefined;
    readonly third: Characters_Entry | undefined;
    readonly drag: DragState;
    readonly exiting: SwipeExit | null;
    readonly enteringUndo: boolean;
    readonly onScroll: M;
    readonly onGesture: (event: CardGestureEvent) => M;
    readonly onInspectImage: M;
    readonly onReset: M;
    readonly onShowAll: M;
  },
) => {
  if (!options.loaded) {
    return h.div
      .class(cn("flex flex-1 items-center justify-center text-sm text-muted-foreground"))
      .children(options.failed ? "Characters could not be loaded." : "Loading characters…");
  }
  if (options.active === undefined) {
    return EmptyDeck(h, {
      total: options.total,
      filter: options.filter,
      onReset: options.onReset,
      onShowAll: options.onShowAll,
    });
  }
  const { active, next, third } = options;
  const activeExit =
    options.exiting !== null && options.exiting.stem === active.card.stem ? options.exiting : null;
  return h.div.class(cn("relative min-h-0 flex-1")).children(
    third !== undefined &&
      h.img
        .key(`preload:${third.stem}`)
        .class(cn("pointer-events-none absolute top-0 left-0 size-px opacity-0"))
        .attrs({
          loading: "eager",
          decoding: "async",
          src: portraitUrl(third.stem, third.modified),
          alt: "",
          "aria-hidden": "true",
        }),
    next !== undefined &&
      DeckCard(h, {
        slot: next,
        role: "peek",
        promoting: activeExit !== null,
        onInspectImage: options.onInspectImage,
      }),
    DeckCard(h, {
      slot: active,
      role: "active",
      drag: options.drag,
      exiting: activeExit,
      enteringUndo: options.enteringUndo,
      onScroll: options.onScroll,
      onGesture: options.onGesture,
      onInspectImage: options.onInspectImage,
    }),
  );
};
