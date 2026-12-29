import type { Html } from "@effect/ui/html";
import {
  ChevronDown,
  ChevronUp,
  Maximize2,
  MessageCircle,
  Pencil,
  RotateCcw,
  Shuffle,
  Star,
  Trash2,
  X,
} from "lucide";
import type { Characters_Entry } from "../../../api/generated.ts";
import { portraitUrl } from "../../../api/Taverne.ts";
import { ago } from "../../../components/ago.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { AppRoute } from "../../../routes.ts";
import { Snippet } from "../Snippet.ts";
import { type Chip, chipStyle } from "../tagChips.ts";
import { type CardDetails, type DeckFilter, dragPreview, type SwipeOutcome } from "./deck.ts";

const filterOptions: ReadonlyArray<{ readonly id: DeckFilter; readonly label: string }> = [
  { id: "all", label: "All" },
  { id: "unchatted", label: "Unchatted" },
  { id: "favourites", label: "Favourites" },
];

/** Top header bar with filter pills, remaining counter, and shuffle button. */
export const DeckHeader = <M>(
  h: Html.H<M>,
  options: {
    readonly filter: DeckFilter;
    readonly remaining: number;
    readonly total: number;
    readonly onFilter: (filter: DeckFilter) => M;
    readonly onShuffle: M;
  },
) =>
  h.header.class(cn("flex flex-wrap items-center gap-2")).children(
    h.h1.class(cn("font-serif text-xl font-semibold sm:text-2xl")).children("Discover"),
    h.span
      .class(cn("text-xs text-muted-foreground"))
      .children(options.total === 0 ? "0 cards" : `${options.remaining} / ${options.total} left`),
    h.div.class(cn("ml-auto flex flex-wrap items-center gap-1.5")).children(
      ...filterOptions.map((item) =>
        h.button
          .class(
            cn(
              "rounded-full bg-muted px-2.5 py-1 text-xs text-muted-foreground transition-colors hover:text-foreground",
              options.filter === item.id && "bg-primary/20 text-foreground",
            ),
          )
          .attrs({ type: "button", "aria-pressed": String(options.filter === item.id) })
          .on("click", options.onFilter(item.id))
          .children(item.label),
      ),
      h.button
        .class(
          cn(
            "inline-flex h-7 items-center gap-1.5 rounded-full border border-border bg-muted/70 px-2.5 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
          ),
        )
        .attrs({ type: "button", title: "Shuffle deck" })
        .on("click", options.onShuffle)
        .children(Icon(h, Shuffle, "size-3.5"), "Shuffle"),
    ),
  );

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

const DetailSection = <M>(h: Html.H<M>, heading: string, text: string) =>
  text === ""
    ? false
    : h.section
        .class(cn("space-y-1"))
        .children(
          h.h3
            .class(cn("text-[11px] font-semibold tracking-wider text-muted-foreground uppercase"))
            .children(heading),
          h.p
            .class(cn("whitespace-pre-wrap text-sm leading-relaxed text-foreground/90"))
            .children(text),
        );

const TagList = <M>(h: Html.H<M>, chips: ReadonlyArray<Chip>, rawTags: ReadonlyArray<string>) => {
  const items =
    chips.length > 0
      ? chips.map((chip) => ({ name: chip.name, style: chipStyle(chip) }))
      : rawTags
          .map((tag) => tag.trim())
          .filter((tag) => tag !== "")
          .map((name) => ({ name, style: {} }));
  if (items.length === 0) return false;
  return h.div
    .class(cn("flex flex-wrap gap-1.5"))
    .children(
      ...items.map((item) =>
        h.span
          .class(
            cn(
              "rounded-full border border-white/10 bg-muted/80 px-2.5 py-0.5 text-xs text-foreground/90",
            ),
          )
          .style(item.style)
          .children(item.name),
      ),
    );
};

/** Subtle card peeking underneath the active card so the deck feels stacked. */
export const NextCardPeek = <M>(h: Html.H<M>, next: Characters_Entry) =>
  h.div
    .class(
      cn(
        "pointer-events-none absolute inset-0 translate-y-2.5 scale-[0.95] overflow-hidden rounded-2xl border border-border/70 bg-muted/80 opacity-60 shadow-xl",
      ),
    )
    .attr("aria-hidden", "true")
    .children(
      h.img.class(cn("size-full object-cover object-top opacity-70")).attrs({
        loading: "eager",
        decoding: "async",
        src: portraitUrl(next.stem, next.modified),
        alt: "",
      }),
      h.div.class(cn("absolute inset-0 bg-background/45")),
    );

/** Scrollable portrait + details card for the active character on top of the deck. */
export const SwipeCardBody = <M>(
  h: Html.H<M>,
  options: {
    readonly card: Characters_Entry;
    readonly chips: ReadonlyArray<Chip>;
    readonly details: CardDetails | undefined;
    readonly loadingDetails: boolean;
    readonly lastChatTime: number | null | undefined;
    readonly drag: { readonly dx: number; readonly dy: number; readonly allowUp: boolean };
    readonly onInspectImage: M;
  },
) => {
  const { card, chips, details, loadingDetails, lastChatTime, drag } = options;
  const preview = dragPreview(drag.dx, drag.dy, drag.allowUp);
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
    Stamp(h, preview.outcome, preview.strength),
    h.div
      .class(
        cn("relative aspect-[3/4] w-full shrink-0 overflow-hidden bg-black/30 sm:aspect-[4/5]"),
      )
      .children(
        h.img.class(cn("size-full select-none object-cover object-top")).attrs({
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
        h.span
          .class(
            cn(
              "pointer-events-none absolute top-3 left-3 flex size-8 items-center justify-center rounded-full bg-black/50 text-foreground/85 backdrop-blur-sm",
            ),
          )
          .attr("aria-hidden", "true")
          .children(Icon(h, Maximize2, "size-4")),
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
            h.h2.class(cn("font-serif text-2xl leading-tight sm:text-3xl")).children(card.name),
            h.div
              .class(
                cn("mt-1 flex items-center justify-between gap-2 text-xs text-muted-foreground"),
              )
              .children(
                h.span.class(cn("truncate")).children(metaParts.join(" · ")),
                h.span
                  .class(cn("inline-flex shrink-0 items-center gap-1 text-foreground/75"))
                  .children("Details", Icon(h, ChevronDown, "size-3.5")),
              ),
          ),
      ),
    h.div.class(cn("flex flex-col gap-4 bg-background/95 px-4 pt-2 pb-6")).children(
      TagList(h, chips, card.tags),
      loadingDetails &&
        h.p.class(cn("text-xs text-muted-foreground")).children("Loading character details…"),
      details !== undefined &&
        h.div
          .class(cn("flex flex-col gap-4"))
          .children(
            DetailSection(h, "Description", details.description),
            DetailSection(h, "Personality", details.personality),
            DetailSection(h, "Scenario", details.scenario),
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
                    .class(
                      cn(
                        "whitespace-pre-wrap rounded-lg border border-border bg-muted/40 px-3 py-2.5 text-sm leading-relaxed text-foreground/90",
                      ),
                    )
                    .children(...Snippet(h, details.firstMes)),
                ),
            DetailSection(h, "Creator notes", details.creatorNotes),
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
                "inline-flex items-center gap-1.5 text-muted-foreground transition-colors hover:text-foreground",
              ),
            )
            .attr("href", AppRoute.print(AppRoute.Character({ params: { card: card.stem } })))
            .children(Icon(h, Pencil, "size-3.5"), "Open full editor"),
          h.span
            .class(
              cn(
                "inline-flex touch-none select-none items-center gap-1 rounded-full bg-muted/70 px-2.5 py-1 text-[11px] text-muted-foreground",
              ),
            )
            .attr("data-swipe-up", "true")
            .children(Icon(h, ChevronUp, "size-3"), "Swipe up to favourite"),
        ),
    ),
  );
};

/** Inline delete confirmation bar shown before permanently removing a character card. */
export const DeleteConfirmBar = <M>(
  h: Html.H<M>,
  options: {
    readonly name: string;
    readonly busy: boolean;
    readonly onConfirm: M;
    readonly onCancel: M;
  },
) =>
  h.div
    .class(
      cn(
        "flex flex-wrap items-center justify-between gap-2 rounded-xl border border-destructive/40 bg-destructive/15 px-3.5 py-2.5 text-xs",
      ),
    )
    .attr("role", "alertdialog")
    .children(
      h.span
        .class(cn("min-w-0 flex-1 text-foreground"))
        .children(`Delete ${options.name}? Chat logs stay intact.`),
      h.div.class(cn("flex items-center gap-1.5")).children(
        h.button
          .class(
            cn(
              "rounded-md bg-destructive px-2.5 py-1 font-semibold text-primary-foreground transition-colors hover:bg-destructive/90 disabled:opacity-50",
            ),
          )
          .attr("type", "button")
          .disabled(options.busy)
          .on("click", options.onConfirm)
          .children(options.busy ? "Deleting…" : "Delete"),
        h.button
          .class(
            cn(
              "rounded-md border border-border bg-muted px-2.5 py-1 text-foreground transition-colors hover:bg-accent",
            ),
          )
          .attr("type", "button")
          .disabled(options.busy)
          .on("click", options.onCancel)
          .children("Cancel"),
      ),
    );

/** Tinder-style bottom controls: Undo, Pass (left), Delete, Favourite (up), and Chat (right). */
export const ActionBar = <M>(
  h: Html.H<M>,
  options: {
    readonly canUndo: boolean;
    readonly hasCard: boolean;
    readonly isFav: boolean;
    readonly busy: boolean;
    readonly onUndo: M;
    readonly onPass: M;
    readonly onDelete: M;
    readonly onFavourite: M;
    readonly onChat: M;
  },
) =>
  h.div.class(cn("flex items-center justify-center gap-3 pt-1 sm:gap-4")).children(
    h.button
      .class(
        cn(
          "flex size-10 items-center justify-center rounded-full border border-border bg-muted/80 text-muted-foreground shadow-md transition hover:scale-105 hover:text-foreground disabled:pointer-events-none disabled:opacity-35",
        ),
      )
      .attrs({ type: "button", "aria-label": "Undo pass", title: "Undo (Z)" })
      .disabled(!options.canUndo || options.busy)
      .on("click", options.onUndo)
      .children(Icon(h, RotateCcw, "size-4")),
    h.button
      .class(
        cn(
          "flex size-14 items-center justify-center rounded-full border border-destructive/40 bg-destructive/15 text-destructive shadow-lg transition hover:scale-105 hover:bg-destructive/25 disabled:pointer-events-none disabled:opacity-35",
        ),
      )
      .attrs({ type: "button", "aria-label": "Pass (swipe left)", title: "Pass (←)" })
      .disabled(!options.hasCard || options.busy)
      .on("click", options.onPass)
      .children(Icon(h, X, "size-7")),
    h.button
      .class(
        cn(
          "flex size-11 items-center justify-center rounded-full border border-destructive/35 bg-destructive/10 text-destructive shadow-md transition hover:scale-105 hover:bg-destructive/20 disabled:pointer-events-none disabled:opacity-35",
        ),
      )
      .attrs({ type: "button", "aria-label": "Delete character", title: "Delete character" })
      .disabled(!options.hasCard || options.busy)
      .on("click", options.onDelete)
      .children(Icon(h, Trash2, "size-4")),
    h.button
      .class(
        cn(
          "flex size-12 items-center justify-center rounded-full border border-dialogue/40 bg-dialogue/15 text-dialogue shadow-lg transition hover:scale-105 hover:bg-dialogue/25 disabled:pointer-events-none disabled:opacity-35",
        ),
      )
      .attrs({
        type: "button",
        "aria-label": "Favourite (swipe up)",
        title: "Favourite (↑)",
      })
      .disabled(!options.hasCard || options.busy)
      .on("click", options.onFavourite)
      .children(Icon(h, Star, cn("size-5", options.isFav && "fill-current"))),
    h.button
      .class(
        cn(
          "flex size-14 items-center justify-center rounded-full border border-positive/45 bg-positive/20 text-positive shadow-lg transition hover:scale-105 hover:bg-positive/30 disabled:pointer-events-none disabled:opacity-35",
        ),
      )
      .attrs({ type: "button", "aria-label": "Chat (swipe right)", title: "Start chat (→)" })
      .disabled(!options.hasCard || options.busy)
      .on("click", options.onChat)
      .children(Icon(h, MessageCircle, "size-6")),
  );

/** Shown when the deck has no cards left to swipe. */
export const EmptyDeck = <M>(
  h: Html.H<M>,
  options: {
    readonly total: number;
    readonly filter: DeckFilter;
    readonly onReset: M;
    readonly onShowAll: M;
  },
) =>
  h.div
    .class(
      cn(
        "flex h-full flex-col items-center justify-center gap-3 rounded-2xl border border-dashed border-border bg-muted/25 p-6 text-center",
      ),
    )
    .children(
      h.p
        .class(cn("font-serif text-2xl"))
        .children(options.total === 0 ? "No characters here yet" : "You've seen the whole deck"),
      h.p
        .class(cn("max-w-xs text-xs text-muted-foreground"))
        .children(
          options.total === 0 && options.filter !== "all"
            ? "Try switching the filter back to All characters."
            : "Shuffle again for a fresh stack, or head back home.",
        ),
      h.div.class(cn("mt-1 flex flex-wrap justify-center gap-2")).children(
        options.total > 0 &&
          h.button
            .class(
              cn(
                "inline-flex h-9 items-center gap-2 rounded-md bg-primary px-4 text-sm font-semibold text-primary-foreground transition-colors hover:bg-primary/90",
              ),
            )
            .attr("type", "button")
            .on("click", options.onReset)
            .children(Icon(h, Shuffle, "size-4"), "Shuffle again"),
        options.filter !== "all" &&
          h.button
            .class(
              cn(
                "inline-flex h-9 items-center gap-2 rounded-md border border-border bg-muted px-4 text-sm font-semibold text-foreground transition-colors hover:bg-accent",
              ),
            )
            .attr("type", "button")
            .on("click", options.onShowAll)
            .children("Show all"),
        h.a
          .class(
            cn(
              "inline-flex h-9 items-center gap-2 rounded-md border border-border bg-muted px-4 text-sm font-semibold text-foreground transition-colors hover:bg-accent",
            ),
          )
          .attr("href", AppRoute.print(AppRoute.Home()))
          .children("Back home"),
      ),
    );
