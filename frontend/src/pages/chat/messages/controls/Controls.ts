import { Component, Mount } from "@effect/ui";
import type { Html } from "@effect/ui/html";
import { Effect, Queue, Schema, Stream } from "effect";
import {
  BookmarkPlus,
  ChevronLeft,
  ChevronRight,
  Code2,
  Copy,
  Ellipsis,
  Eye,
  EyeOff,
  FastForward,
  GitBranch,
  type IconNode,
  Pencil,
  Rewind,
  RotateCcw,
  Trash2,
} from "lucide";
import { cn } from "../../../../components/ui/cn.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import { iconButton } from "../../../../components/ui/Panel.ts";
import { ChatPageMessage } from "../../actions.ts";
import { SpeakAction } from "../../extensions/speech/Speak.ts";
import { TranslateAction } from "../../extensions/translate/TranslateAction.ts";
import { type Message, shownText } from "../Message.ts";

/** A message as the chat draws it, live while it streams. */
export interface Shown {
  readonly key: string;
  readonly index: number;
  readonly message: Message;
  readonly streaming: boolean;
  /** Whether the message is the server's, so it can be changed, and not one still arriving. */
  readonly stored: boolean;
}

/** What the chat lets a person do to its messages right now. */
export interface Controls {
  readonly busy: boolean;
  readonly last: number;
  readonly editing: {
    readonly index: number;
    readonly text: string;
    readonly saving: boolean;
  } | null;
  /**
   * Whether a message can be forked from, as a branch or a checkpoint. Only a
   * character's chat can: the server's fork routes take a card, not a group.
   */
  readonly forks: boolean;
  /**
   * The chat an action that changes a message names, with the revision it
   * changes it at. A group's chat is none: its messages are changed through
   * routes of their own.
   */
  readonly open: { readonly card: string; readonly chat: string; readonly revision: string } | null;
  /** The message whose menu of rarer actions is open. */
  readonly more: number | null;
  /** The message whose raw and post-regex source is expanded. */
  readonly source: number | null;
}

type H = Html.H<ChatPageMessage>;

const IconButton = (
  h: H,
  icon: IconNode,
  label: string,
  message: ChatPageMessage,
  className?: string,
) =>
  h.button
    .class(cn(iconButton, className))
    .attrs({ type: "button", "aria-label": label, title: label })
    .on("click", message)
    .children(Icon(h, icon, "size-4"));

/** Whether a message's actions work: a stored one, while nothing streams or is edited. */
export const actionable = (shown: Shown, controls: Controls) =>
  shown.stored && !controls.busy && controls.editing === null;

const row = cn(
  "flex h-11 w-full items-center gap-2.5 rounded-md px-2.5 text-left text-sm text-foreground transition-colors hover:bg-accent sm:h-9",
);

const Row = (h: H, icon: IconNode, label: string, message: ChatPageMessage, className?: string) =>
  h.button
    .class(cn(row, className))
    .attrs({ type: "button", role: "menuitem" })
    .on("click", message)
    .children(Icon(h, icon, "size-4 text-muted-foreground"), label);

const MenuRows = (h: H, shown: Shown, controls: Controls, includeMobileEdit: boolean) => {
  const { index, message } = shown;
  const hidden = message.is_system === true;
  return [
    includeMobileEdit &&
      Row(
        h,
        Pencil,
        "Edit",
        ChatPageMessage.ClickedEdit({ index, text: message.mes }),
        "sm:hidden",
      ),
    Row(h, Copy, "Copy", ChatPageMessage.ClickedCopy({ text: shownText(message) })),
    Row(
      h,
      Code2,
      controls.source === index ? "Hide source" : "View source",
      ChatPageMessage.ClickedToggleSource({ index }),
    ),
    controls.forks &&
      Row(h, GitBranch, "Branch from here", ChatPageMessage.ClickedBranch({ index })),
    controls.forks &&
      Row(h, BookmarkPlus, "Checkpoint here", ChatPageMessage.ClickedCheckpoint({ index })),
    Row(
      h,
      hidden ? Eye : EyeOff,
      hidden ? "Show to the model" : "Hide from the model",
      ChatPageMessage.ClickedHide({ index, hidden: !hidden }),
    ),
    Row(
      h,
      Trash2,
      "Delete",
      ChatPageMessage.ClickedDelete({ index, from: false }),
      "text-destructive hover:bg-destructive/15",
    ),
    index < controls.last &&
      Row(
        h,
        Rewind,
        "Rewind from here",
        ChatPageMessage.ClickedDelete({ index, from: true }),
        "text-destructive hover:bg-destructive/15",
      ),
  ];
};

/**
 * The actions a message needs now and then, behind one button so a phone's
 * row under the message stays one row. The popover sits in the top layer, so
 * the chat's scrolling box cannot clip it, and is placed under its button
 * with CSS anchor positioning, above it where the screen ends; a browser
 * without anchor positioning shows it where it would stand in the page.
 */
const More = (
  h: H,
  shown: Shown,
  controls: Controls,
  live: boolean,
  includeMobileEdit: boolean,
) => {
  const { index } = shown;
  const id = `message-more-${index}`;
  const anchor = `--message-more-${index}`;
  const open = live && controls.more === index;
  return [
    h.button
      .class(cn(iconButton, "[anchor-name:var(--anchor)]", open && "bg-accent text-foreground"))
      .attrs({
        type: "button",
        "aria-label": "More actions",
        title: "More actions",
        "aria-haspopup": "menu",
        "aria-expanded": open ? "true" : "false",
        popovertarget: id,
      })
      .style({ "--anchor": anchor })
      .children(Icon(h, Ellipsis, "size-4")),
    h.div
      .class(
        cn(
          "inset-auto my-1 w-52 max-w-[calc(100vw-1rem)] flex-col gap-0.5 rounded-xl border border-border bg-popover p-1.5 text-foreground shadow-xl backdrop-blur-xl open:flex",
          "[position-anchor:var(--anchor)] [position-area:block-end_span-inline-end] [position-try-fallbacks:flip-block,flip-inline,flip-block_flip-inline]",
        ),
      )
      .attrs({ id, role: "menu" })
      .style({ "--anchor": anchor })
      .popover("auto", open)
      .on("toggle", ({ open }) => ChatPageMessage.ToggledMore({ index, open }))
      .children(...(open ? MenuRows(h, shown, controls, includeMobileEdit) : [])),
  ];
};

/**
 * The actions on one message, shown while the pointer or focus is on it: the
 * ones a reader reaches for on every reply in a row that fits a phone, the
 * rest in [`More`]. When `compact` is set, older messages collapse to a single
 * overflow button on mobile so the stream stays uncluttered. While the message
 * is not [`actionable`] the bar stays mounted but hidden and inert, so a send
 * or an edit does not remount every message's speech and translate actions.
 */
export const Toolbar = (
  h: H,
  shown: Shown,
  controls: Controls,
  className = "justify-end",
  compact = false,
) => {
  const { index, message } = shown;
  const last = index === controls.last;
  const live = actionable(shown, controls);
  const hideCompact = compact ? "max-sm:hidden" : undefined;
  return h.div
    .class(
      cn(
        "flex items-center gap-0 transition-opacity sm:gap-0.5 pointer-fine:group-hover:opacity-100 pointer-fine:focus-within:opacity-100",
        last ? "pointer-fine:opacity-55" : "pointer-fine:opacity-0",
        live && controls.more === index && "pointer-fine:opacity-100",
        !live && "invisible",
        className,
      ),
    )
    .attr("inert", live ? undefined : "")
    .children(
      last &&
        IconButton(h, RotateCcw, "Regenerate", ChatPageMessage.AskedReply({ kind: "regenerate" })),
      last &&
        IconButton(h, FastForward, "Continue", ChatPageMessage.AskedReply({ kind: "continue" })),
      IconButton(
        h,
        Pencil,
        "Edit",
        ChatPageMessage.ClickedEdit({ index, text: message.mes }),
        hideCompact,
      ),
      h.div.class(cn("contents", compact && "max-sm:hidden")).children(
        SpeakAction(h, shown.key, message, (reason) => ChatPageMessage.FailedChange({ reason })),
        controls.open !== null &&
          TranslateAction(h, {
            key: String(index),
            props: {
              ...controls.open,
              index,
              translated: message.extra?.display_text !== undefined,
            },
            onEmit: { Failed: ({ reason }) => ChatPageMessage.FailedChange({ reason }) },
          }),
      ),
      ...More(h, shown, controls, live, compact),
    );
};

/** Focuses a text box on mount, with the caret after its text. */
export const FocusAtEnd = Mount.make(
  "FocusAtEnd",
  { args: {} },
  (node: HTMLTextAreaElement | HTMLInputElement) =>
    Effect.sync(() => {
      node.focus();
      node.setSelectionRange(node.value.length, node.value.length);
    }).pipe(Effect.andThen(Effect.never), Effect.as(Component.noop)),
);

const textButton = cn(
  "inline-flex h-9 items-center rounded-md px-3.5 text-sm font-medium transition-colors hover:bg-accent sm:h-8 sm:px-3 sm:text-xs",
);

/** A message's text in a box to change it: Ctrl+Enter saves, Escape leaves it as it was. */
export const Editor = (h: H, text: string, saving = false) =>
  h.div.class(cn("flex flex-col gap-2")).children(
    h.textarea
      .class(
        cn(
          "min-h-24 w-full resize-y rounded-md border border-border bg-input px-3 py-2 text-base leading-6 outline-none focus:border-primary/50 disabled:opacity-60 sm:text-[15px]",
        ),
      )
      .attrs({
        "aria-label": "Message text",
        rows: String(
          Math.min(18, Math.max(3, text.split("\n").length + Math.ceil(text.length / 90))),
        ),
      })
      .disabled(saving)
      .value(text)
      .onMount(FocusAtEnd({}))
      .on("input", ({ value }) => ChatPageMessage.UpdatedEdit({ text: value }))
      .on(
        "keydown",
        ({ key, ctrl, meta }) =>
          saving
            ? undefined
            : key === "Escape"
              ? ChatPageMessage.CancelledEdit()
              : key === "Enter" && (ctrl || meta)
                ? ChatPageMessage.SubmittedEdit()
                : undefined,
        { preventDefault: true },
      ),
    h.div.class(cn("flex justify-end gap-2")).children(
      h.button
        .class(cn(textButton, "text-muted-foreground disabled:opacity-40"))
        .attr("type", "button")
        .disabled(saving)
        .on("click", ChatPageMessage.CancelledEdit())
        .children("Cancel"),
      h.button
        .class(
          cn(
            textButton,
            "bg-primary text-primary-foreground hover:bg-primary/90 disabled:opacity-40",
          ),
        )
        .attr("type", "button")
        .disabled(saving)
        .on("click", ChatPageMessage.SubmittedEdit())
        .children(saving ? "Saving…" : "Save"),
    ),
  );

const swipeButton = cn(
  "flex size-9 items-center justify-center rounded-md transition-colors hover:bg-accent hover:text-foreground disabled:pointer-events-none disabled:opacity-30 sm:size-7",
);

/** The message the → key or the right arrow sends: the next swipe, or a new one past the last. */
export const nextSwipe = (index: number, message: Message): ChatPageMessage => {
  const at = message.swipe_id ?? 0;
  return at < (message.swipes?.length ?? 0) - 1
    ? ChatPageMessage.PickedSwipe({ index, swipe: at + 1 })
    : ChatPageMessage.AskedReply({ kind: "swipe" });
};

const swipeOutcome = (
  dx: number,
  dy: number,
  state: { readonly index: number; readonly at: number; readonly count: number },
): ChatPageMessage | undefined => {
  if (Math.abs(dx) < 72 || Math.abs(dx) < Math.abs(dy) * 1.8) return undefined;
  if (dx > 0) {
    return state.at > 0
      ? ChatPageMessage.PickedSwipe({ index: state.index, swipe: state.at - 1 })
      : undefined;
  }
  return state.at < state.count - 1
    ? ChatPageMessage.PickedSwipe({ index: state.index, swipe: state.at + 1 })
    : ChatPageMessage.AskedReply({ kind: "swipe" });
};

const hasHorizontalScroll = (target: EventTarget | null, bound: HTMLElement): boolean => {
  let el = target instanceof Element ? target : null;
  while (el !== null && el !== bound) {
    if (el.scrollWidth > el.clientWidth + 2) {
      const overflowX = getComputedStyle(el).overflowX;
      if (overflowX === "auto" || overflowX === "scroll") return true;
    }
    el = el.parentElement;
  }
  return false;
};

/**
 * Horizontal touch swipe gesture on the last character message: swiping left
 * advances or generates a swipe; swiping right returns to the previous swipe.
 */
export const TouchSwipe = Mount.makeStream(
  "TouchSwipe",
  {
    args: {
      enabled: Schema.Boolean,
      index: Schema.Number,
      at: Schema.Number,
      count: Schema.Number,
    },
  },
  (node: HTMLElement, initial, changes) => {
    let current = initial;
    return Stream.callback<ChatPageMessage>((queue) =>
      Effect.acquireRelease(
        Effect.sync(() => {
          let startX = 0;
          let startY = 0;
          let tracking = false;
          const onStart = (event: TouchEvent) => {
            const touch =
              current.enabled && event.touches.length === 1 ? event.touches[0] : undefined;
            if (touch === undefined || hasHorizontalScroll(event.target, node)) return;
            startX = touch.clientX;
            startY = touch.clientY;
            tracking = true;
          };
          const onCancel = () => {
            tracking = false;
          };
          const onEnd = (event: TouchEvent) => {
            const touch = tracking && current.enabled ? event.changedTouches[0] : undefined;
            tracking = false;
            if (touch === undefined || (globalThis.getSelection?.()?.toString().length ?? 0) > 0)
              return;
            const action = swipeOutcome(touch.clientX - startX, touch.clientY - startY, current);
            if (action !== undefined) Queue.offerUnsafe(queue, action);
          };
          node.addEventListener("touchstart", onStart, { passive: true });
          node.addEventListener("touchend", onEnd, { passive: true });
          node.addEventListener("touchcancel", onCancel, { passive: true });
          return { onStart, onEnd, onCancel };
        }),
        ({ onStart, onEnd, onCancel }) =>
          Effect.sync(() => {
            node.removeEventListener("touchstart", onStart);
            node.removeEventListener("touchend", onEnd);
            node.removeEventListener("touchcancel", onCancel);
          }),
      ),
    ).pipe(
      Stream.merge(
        changes.pipe(
          Stream.tap((next) =>
            Effect.sync(() => {
              current = next;
            }),
          ),
          Stream.drain,
        ),
      ),
    );
  },
);

/** The ‹ n / m › of a character's message; past the last swipe of the chat's last message is a new one. */
export const Swipes = (h: H, shown: Shown, controls: Controls) => {
  const { index, message } = shown;
  const count = message.swipes?.length ?? 0;
  const at = message.swipe_id ?? 0;
  const live = actionable(shown, controls);
  const grows = index === controls.last;
  if (count < 2 && !(grows && live)) return undefined;
  return h.div
    .class(
      cn("flex h-9 shrink-0 items-center gap-0.5 text-xs text-muted-foreground sm:h-8 sm:gap-1"),
    )
    .children(
      h.button
        .class(swipeButton)
        .attrs({ type: "button", "aria-label": "Previous swipe" })
        .disabled(!live || at === 0)
        .on("click", ChatPageMessage.PickedSwipe({ index, swipe: at - 1 }))
        .children(Icon(h, ChevronLeft, "size-4")),
      h.span
        .class(cn("min-w-8 text-center tabular-nums sm:min-w-10"))
        .children(`${at + 1} / ${Math.max(count, 1)}`),
      h.button
        .class(swipeButton)
        .attrs({
          type: "button",
          "aria-label": at < count - 1 ? "Next swipe" : "New swipe",
        })
        .disabled(!live || (at >= count - 1 && !grows))
        .on("click", nextSwipe(index, message))
        .children(Icon(h, ChevronRight, "size-4")),
    );
};
