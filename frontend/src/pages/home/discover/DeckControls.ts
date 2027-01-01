import type { Html } from "@effect/ui/html";
import {
  MessageCircle,
  RotateCcw,
  Shuffle,
  SlidersHorizontal,
  Sparkles,
  Star,
  Trash2,
  X,
} from "lucide";
import type { Discover_DeckFilter, Discover_DeckMode } from "../../../api/generated.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { AppRoute } from "../../../routes.ts";

const filterOptions: ReadonlyArray<{ readonly id: Discover_DeckFilter; readonly label: string }> = [
  { id: "all", label: "All" },
  { id: "unchatted", label: "Unchatted" },
  { id: "favourites", label: "Favourites" },
];

const modeBtn = cn(
  "inline-flex min-h-9 items-center gap-1 rounded-full px-2.5 py-1 text-xs whitespace-nowrap text-muted-foreground transition-colors hover:text-foreground sm:min-h-0 sm:py-0.5",
);
const toolBtn = cn(
  "inline-flex h-9 shrink-0 items-center gap-1.5 rounded-full border border-border bg-muted/70 px-3 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:h-7 sm:px-2.5",
);

/** Top header bar with mode toggle, filter pills, remaining counter, AI tuning, and refresh. */
export const DeckHeader = <M>(
  h: Html.H<M>,
  options: {
    readonly filter: Discover_DeckFilter;
    readonly mode: Discover_DeckMode;
    readonly remaining: number;
    readonly total: number;
    readonly tuningOpen: boolean;
    readonly onMode: (mode: Discover_DeckMode) => M;
    readonly onFilter: (filter: Discover_DeckFilter) => M;
    readonly onToggleTuning: M;
    readonly onShuffle: M;
  },
) =>
  h.header.class(cn("flex flex-col gap-2 sm:flex-row sm:flex-wrap sm:items-center")).children(
    h.div.class(cn("flex items-center gap-2 sm:contents")).children(
      h.h1.class(cn("font-serif text-xl font-semibold sm:text-2xl")).children("Discover"),
      h.span
        .class(cn("text-xs text-muted-foreground tabular-nums"))
        .children(options.total === 0 ? "0 cards" : `${options.remaining} / ${options.total} left`),
      h.div.class(cn("ml-auto flex items-center gap-1.5 sm:order-3 sm:ml-0")).children(
        h.button
          .class(
            cn(toolBtn, options.tuningOpen && "border-primary/40 bg-primary/15 text-foreground"),
          )
          .attrs({
            type: "button",
            title: "Recommender embeddings & AI retagging",
            "aria-expanded": String(options.tuningOpen),
          })
          .on("click", options.onToggleTuning)
          .children(Icon(h, SlidersHorizontal, "size-3.5"), "AI"),
        h.button
          .class(toolBtn)
          .attrs({
            type: "button",
            title: options.mode === "for_you" ? "Refresh picks" : "Reshuffle deck",
          })
          .on("click", options.onShuffle)
          .children(
            Icon(h, Shuffle, "size-3.5"),
            options.mode === "for_you" ? "Refresh" : "Reshuffle",
          ),
      ),
    ),
    h.div
      .class(
        cn(
          "flex w-full items-center gap-1.5 overflow-x-auto pb-0.5 scrollbar-none sm:order-2 sm:ml-auto sm:w-auto sm:overflow-visible sm:pb-0",
        ),
      )
      .children(
        h.div
          .class(
            cn(
              "inline-flex shrink-0 items-center rounded-full border border-border bg-muted/70 p-0.5",
            ),
          )
          .children(
            h.button
              .class(cn(modeBtn, options.mode === "for_you" && "bg-primary/20 text-foreground"))
              .attrs({ type: "button", "aria-pressed": String(options.mode === "for_you") })
              .on("click", options.onMode("for_you"))
              .children(Icon(h, Sparkles, "size-3"), "For you"),
            h.button
              .class(cn(modeBtn, options.mode === "shuffle" && "bg-primary/20 text-foreground"))
              .attrs({ type: "button", "aria-pressed": String(options.mode === "shuffle") })
              .on("click", options.onMode("shuffle"))
              .children(Icon(h, Shuffle, "size-3"), "Shuffle"),
          ),
        ...filterOptions.map((item) =>
          h.button
            .class(
              cn(
                "min-h-9 shrink-0 rounded-full bg-muted px-3 py-1 text-xs whitespace-nowrap text-muted-foreground transition-colors hover:text-foreground sm:min-h-0 sm:px-2.5",
                options.filter === item.id && "bg-primary/20 text-foreground",
              ),
            )
            .attrs({ type: "button", "aria-pressed": String(options.filter === item.id) })
            .on("click", options.onFilter(item.id))
            .children(item.label),
        ),
      ),
  );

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
              "inline-flex h-9 items-center rounded-md bg-destructive px-3 font-semibold text-primary-foreground transition-colors hover:bg-destructive/90 disabled:opacity-50 sm:h-7 sm:px-2.5",
            ),
          )
          .attr("type", "button")
          .disabled(options.busy)
          .on("click", options.onConfirm)
          .children(options.busy ? "Deleting…" : "Delete"),
        h.button
          .class(
            cn(
              "inline-flex h-9 items-center rounded-md border border-border bg-muted px-3 text-foreground transition-colors hover:bg-accent sm:h-7 sm:px-2.5",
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
          "flex size-10 items-center justify-center rounded-full border border-border bg-muted/80 text-muted-foreground shadow-md transition hover:scale-105 hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring active:scale-95 disabled:pointer-events-none disabled:opacity-35",
        ),
      )
      .attrs({ type: "button", "aria-label": "Undo pass", title: "Undo (Z)" })
      .disabled(!options.canUndo || options.busy)
      .on("click", options.onUndo)
      .children(Icon(h, RotateCcw, "size-4")),
    h.button
      .class(
        cn(
          "flex size-14 items-center justify-center rounded-full border border-destructive/40 bg-destructive/15 text-destructive shadow-lg transition hover:scale-105 hover:bg-destructive/25 focus-visible:ring-2 focus-visible:ring-ring active:scale-95 disabled:pointer-events-none disabled:opacity-35",
        ),
      )
      .attrs({ type: "button", "aria-label": "Pass (swipe left)", title: "Pass (←)" })
      .disabled(!options.hasCard || options.busy)
      .on("click", options.onPass)
      .children(Icon(h, X, "size-7")),
    h.button
      .class(
        cn(
          "flex size-12 items-center justify-center rounded-full border border-dialogue/40 bg-dialogue/15 text-dialogue shadow-lg transition hover:scale-105 hover:bg-dialogue/25 focus-visible:ring-2 focus-visible:ring-ring active:scale-95 disabled:pointer-events-none disabled:opacity-35",
        ),
      )
      .attrs({ type: "button", "aria-label": "Favourite (swipe up)", title: "Favourite (↑)" })
      .disabled(!options.hasCard || options.busy)
      .on("click", options.onFavourite)
      .children(Icon(h, Star, cn("size-5", options.isFav && "fill-current"))),
    h.button
      .class(
        cn(
          "flex size-14 items-center justify-center rounded-full border border-positive/45 bg-positive/20 text-positive shadow-lg transition hover:scale-105 hover:bg-positive/30 focus-visible:ring-2 focus-visible:ring-ring active:scale-95 disabled:pointer-events-none disabled:opacity-35",
        ),
      )
      .attrs({ type: "button", "aria-label": "Chat (swipe right)", title: "Start chat (→)" })
      .disabled(!options.hasCard || options.busy)
      .on("click", options.onChat)
      .children(Icon(h, MessageCircle, "size-6")),
    h.button
      .class(
        cn(
          "flex size-10 items-center justify-center rounded-full border border-border bg-muted/80 text-muted-foreground shadow-md transition hover:scale-105 hover:border-destructive/40 hover:bg-destructive/15 hover:text-destructive focus-visible:ring-2 focus-visible:ring-ring active:scale-95 disabled:pointer-events-none disabled:opacity-35",
        ),
      )
      .attrs({ type: "button", "aria-label": "Delete character", title: "Delete character" })
      .disabled(!options.hasCard || options.busy)
      .on("click", options.onDelete)
      .children(Icon(h, Trash2, "size-4")),
  );

/** Shown when the deck has no cards left to swipe. */
export const EmptyDeck = <M>(
  h: Html.H<M>,
  options: {
    readonly total: number;
    readonly filter: Discover_DeckFilter;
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
