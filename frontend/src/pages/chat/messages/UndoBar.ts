import type { Html } from "@effect/ui/html";
import { AlertTriangle, Bookmark, ChevronUp, Code2, GitBranch, ImageOff, Undo2, X } from "lucide";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { chatUrl } from "../../../routes.ts";
import { ChatPageMessage } from "../actions.ts";
import type { Message } from "./Message.ts";

/**
 * What stands under text whose media was held back: what happened, and the
 * one button that settles it for this character. A group settles nothing of
 * its own, so there it only says what happened.
 */
export const BlockedMedia = (
  h: Html.H<ChatPageMessage>,
  card: string | undefined,
  what = "External media in this message was blocked.",
) =>
  h.div
    .class(
      cn(
        "mt-3 flex flex-wrap items-center gap-x-3 gap-y-2 rounded-lg border border-dashed border-border bg-glass px-3 py-2 text-xs text-muted-foreground backdrop-blur-sm",
      ),
    )
    .attr("role", "status")
    .children(
      Icon(h, ImageOff, "size-4 shrink-0"),
      h.span.class(cn("min-w-0 flex-1")).children(what),
      card !== undefined &&
        h.button
          .class(
            cn(
              "inline-flex h-8 shrink-0 items-center rounded-md bg-primary px-2.5 text-xs font-semibold text-primary-foreground transition-colors hover:bg-primary/90 sm:h-7",
            ),
          )
          .attr("type", "button")
          .on("click", ChatPageMessage.ClickedAllowMedia())
          .children("Allow for this character"),
    );

/** The note that a message or rewind is about to be deleted, with undo and delete-now buttons. */
export const UndoBar = (h: Html.H<ChatPageMessage>, from = false) =>
  h.div
    .class(
      cn(
        "absolute bottom-28 left-1/2 z-10 flex max-w-[calc(100%-1rem)] -translate-x-1/2 items-center gap-2.5 rounded-full border border-border bg-popover py-1.5 pr-1.5 pl-4 text-sm shadow-lg backdrop-blur sm:bottom-24 sm:gap-3",
      ),
    )
    .attr("role", "status")
    .children(
      h.span.class(cn("truncate")).children(from ? "Rewinding from here" : "Message deleted"),
      h.button
        .class(
          cn(
            "inline-flex shrink-0 items-center gap-1.5 rounded-full bg-accent px-3 py-1 font-medium transition-colors hover:bg-primary hover:text-primary-foreground",
          ),
        )
        .attr("type", "button")
        .on("click", ChatPageMessage.ClickedUndo())
        .children(Icon(h, Undo2, "size-3.5"), "Undo"),
      h.button
        .class(
          cn(
            "flex size-8 shrink-0 items-center justify-center rounded-full text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-7",
          ),
        )
        .attrs({ type: "button", "aria-label": "Delete now", title: "Delete now" })
        .on("click", ChatPageMessage.ClickedDeleteNow())
        .children(Icon(h, X, "size-3.5")),
    );

/** Button at the top of a long chat to load the previous page of messages. */
export const EarlierBar = (h: Html.H<ChatPageMessage>, remaining: number, loading: boolean) =>
  remaining > 0 &&
  h.div.class(cn("flex justify-center pb-2")).children(
    h.button
      .class(
        cn(
          "inline-flex h-8 items-center gap-1.5 rounded-full border border-border bg-black/20 px-4 text-xs font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:opacity-50",
        ),
      )
      .attr("type", "button")
      .disabled(loading)
      .on("click", ChatPageMessage.ClickedLoadEarlier())
      .children(
        Icon(h, ChevronUp, "size-3.5"),
        loading
          ? "Loading earlier messages…"
          : `Load earlier messages (${remaining.toLocaleString()} older)`,
      ),
  );

/** Dismissible notice shown when a reply missed the cached prompt prefix. */
export const CacheBreakBanner = (h: Html.H<ChatPageMessage>, text: string) =>
  h.div
    .class(
      cn(
        "mx-2 mb-2 flex items-center gap-2 rounded-lg border border-dialogue/35 bg-dialogue/10 px-3 py-2 text-xs text-foreground sm:mx-5",
      ),
    )
    .attr("role", "status")
    .children(
      Icon(h, AlertTriangle, "size-3.5 shrink-0 text-dialogue"),
      h.span.class(cn("min-w-0 flex-1 text-muted-foreground")).children(text),
      h.button
        .class(
          cn(
            "flex size-8 shrink-0 items-center justify-center rounded text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-6",
          ),
        )
        .attrs({ type: "button", "aria-label": "Dismiss cache notice" })
        .on("click", ChatPageMessage.ClickedDismissCacheBreak())
        .children(Icon(h, X, "size-3.5")),
    );

/** Inline links to branches and checkpoints created from a message. */
export const ForkLinks = (
  h: Html.H<ChatPageMessage>,
  card: string | undefined,
  message: Message,
) => {
  if (card === undefined) return undefined;
  const branches = message.extra?.branches ?? [];
  const checkpoint = message.extra?.bookmark_link;
  if (branches.length === 0 && (checkpoint === undefined || checkpoint === "")) return undefined;
  return h.div.class(cn("mt-2.5 flex flex-wrap gap-1.5")).children(
    ...(checkpoint !== undefined && checkpoint !== ""
      ? [
          h.a
            .class(
              cn(
                "inline-flex items-center gap-1 rounded-full border border-primary/30 bg-primary/10 px-2.5 py-0.5 text-[11px] font-medium text-foreground transition-colors hover:bg-primary/20",
              ),
            )
            .attrs({ href: chatUrl(card, checkpoint), title: `Open checkpoint ${checkpoint}` })
            .children(Icon(h, Bookmark, "size-3 text-primary"), checkpoint),
        ]
      : []),
    ...branches.map((branch) =>
      h.a
        .class(
          cn(
            "inline-flex items-center gap-1 rounded-full border border-border bg-black/20 px-2.5 py-0.5 text-[11px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
          ),
        )
        .attrs({ href: chatUrl(card, branch), title: `Open branch ${branch}` })
        .children(Icon(h, GitBranch, "size-3"), branch),
    ),
  );
};

/** Raw and post-display-script source inspection panel inside a message card. */
export const SourceView = (
  h: Html.H<ChatPageMessage>,
  index: number,
  raw: string,
  formatted: string,
) =>
  h.div
    .class(
      cn(
        "mt-3 flex flex-col gap-2 rounded-lg border border-border bg-black/30 p-3 text-xs text-muted-foreground",
      ),
    )
    .children(
      h.div.class(cn("flex items-center gap-2 text-foreground")).children(
        Icon(h, Code2, "size-3.5 text-primary"),
        h.span.class(cn("font-medium")).children("Message source"),
        h.button
          .class(
            cn(
              "ml-auto inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
            ),
          )
          .attr("type", "button")
          .on("click", ChatPageMessage.ClickedToggleSource({ index }))
          .children(Icon(h, X, "size-3"), "Close"),
      ),
      h.div
        .class(cn("flex flex-col gap-1"))
        .children(
          h.span.class(cn("text-[11px] uppercase tracking-wide")).children("Raw"),
          h.pre
            .class(
              cn(
                "max-h-56 overflow-x-auto overflow-y-auto rounded border border-border bg-black/30 p-2 font-mono text-[11px] leading-5 whitespace-pre-wrap wrap-anywhere",
              ),
            )
            .children(raw === "" ? "(empty)" : raw),
        ),
      formatted !== raw &&
        h.div
          .class(cn("flex flex-col gap-1"))
          .children(
            h.span
              .class(cn("text-[11px] uppercase tracking-wide"))
              .children("After display scripts & folding"),
            h.pre
              .class(
                cn(
                  "max-h-56 overflow-x-auto overflow-y-auto rounded border border-border bg-black/30 p-2 font-mono text-[11px] leading-5 whitespace-pre-wrap wrap-anywhere",
                ),
              )
              .children(formatted),
          ),
    );
