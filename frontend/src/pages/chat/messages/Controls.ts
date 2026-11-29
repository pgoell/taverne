import { Component, Mount } from "@effect/ui";
import type { Html } from "@effect/ui/html";
import { Effect } from "effect";
import {
  ChevronLeft,
  ChevronRight,
  Copy,
  Eye,
  EyeOff,
  FastForward,
  GitBranch,
  type IconNode,
  Pencil,
  RotateCcw,
  Trash2,
} from "lucide";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { ChatPageMessage } from "../actions.ts";
import { SpeakAction } from "../extensions/speech/Speak.ts";
import { TranslateAction } from "../extensions/translate/TranslateAction.ts";
import { type Message, type ChatPage as Page, shownText } from "./Message.ts";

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
  readonly editing: { readonly index: number; readonly text: string } | null;
  /** Whether a message can start a new chat from it, which only a character's chat can. */
  readonly branches: boolean;
  /**
   * The chat an action that changes a message names, with the revision it
   * changes it at. A group's chat is none: its messages are changed through
   * routes of their own.
   */
  readonly open: { readonly card: string; readonly chat: string; readonly revision: string } | null;
}

/** What a chat on screen lets a person do to its messages, from what it holds. */
export const controlsOf = (chat: {
  readonly busy: boolean;
  readonly editing: Controls["editing"];
  /** The character whose chat this is; a group's chat has none. */
  readonly card: string | undefined;
  readonly chat: string | undefined;
  readonly page: Page | undefined;
}): Controls => ({
  busy: chat.busy,
  last: (chat.page?.total ?? 0) - 1,
  editing: chat.editing,
  branches: chat.card !== undefined,
  open:
    chat.card === undefined || chat.chat === undefined || chat.page === undefined
      ? null
      : { card: chat.card, chat: chat.chat, revision: chat.page.revision },
});

type H = Html.H<ChatPageMessage>;

const IconButton = (
  h: H,
  icon: IconNode,
  label: string,
  message: ChatPageMessage,
  className?: string,
) =>
  h.button
    .class(
      cn(
        "flex size-8 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
        className,
      ),
    )
    .attrs({ type: "button", "aria-label": label, title: label })
    .on("click", message)
    .children(Icon(h, icon, "size-4"));

/** Whether a message gets its actions: a stored one, while nothing streams or is edited. */
export const actionable = (shown: Shown, controls: Controls) =>
  shown.stored && !controls.busy && controls.editing === null;

/** The actions on one message, shown while the pointer or focus is on it. */
export const Toolbar = (h: H, shown: Shown, controls: Controls) => {
  const { index, message } = shown;
  const hidden = message.is_system === true;
  const last = index === controls.last;
  return h.div
    .class(
      cn(
        "flex items-center gap-0.5 transition-opacity pointer-fine:opacity-0 pointer-fine:group-hover:opacity-100 pointer-fine:focus-within:opacity-100",
      ),
    )
    .children(
      last &&
        IconButton(h, RotateCcw, "Regenerate", ChatPageMessage.AskedReply({ kind: "regenerate" })),
      last &&
        IconButton(h, FastForward, "Continue", ChatPageMessage.AskedReply({ kind: "continue" })),
      IconButton(h, Pencil, "Edit", ChatPageMessage.ClickedEdit({ index, text: message.mes })),
      IconButton(h, Copy, "Copy", ChatPageMessage.ClickedCopy({ text: shownText(message) })),
      SpeakAction(h, shown.key, message),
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
      controls.branches &&
        IconButton(h, GitBranch, "Branch from here", ChatPageMessage.ClickedBranch({ index })),
      IconButton(
        h,
        hidden ? Eye : EyeOff,
        hidden ? "Show to the model" : "Hide from the model",
        ChatPageMessage.ClickedHide({ index, hidden: !hidden }),
      ),
      IconButton(
        h,
        Trash2,
        "Delete",
        ChatPageMessage.ClickedDelete({ index }),
        "hover:text-destructive",
      ),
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
  "rounded-md px-3 py-1.5 text-xs font-medium transition-colors hover:bg-accent",
);

/** A message's text in a box to change it: Ctrl+Enter saves, Escape leaves it as it was. */
export const Editor = (h: H, text: string) =>
  h.div.class(cn("flex flex-col gap-2")).children(
    h.textarea
      .class(
        cn(
          "min-h-24 w-full resize-y rounded-md border border-border bg-input px-3 py-2 text-[15px] leading-6 outline-none focus:border-primary/50",
        ),
      )
      .attrs({
        "aria-label": "Message text",
        rows: String(
          Math.min(18, Math.max(3, text.split("\n").length + Math.ceil(text.length / 90))),
        ),
      })
      .value(text)
      .onMount(FocusAtEnd({}))
      .on("input", ({ value }) => ChatPageMessage.UpdatedEdit({ text: value }))
      .on(
        "keydown",
        ({ key, ctrl, meta }) =>
          key === "Escape"
            ? ChatPageMessage.CancelledEdit()
            : key === "Enter" && (ctrl || meta)
              ? ChatPageMessage.SubmittedEdit()
              : undefined,
        { preventDefault: true },
      ),
    h.div
      .class(cn("flex justify-end gap-2"))
      .children(
        h.button
          .class(cn(textButton, "text-muted-foreground"))
          .attr("type", "button")
          .on("click", ChatPageMessage.CancelledEdit())
          .children("Cancel"),
        h.button
          .class(cn(textButton, "bg-primary text-primary-foreground hover:bg-primary/90"))
          .attr("type", "button")
          .on("click", ChatPageMessage.SubmittedEdit())
          .children("Save"),
      ),
  );

const swipeButton = cn(
  "flex size-7 items-center justify-center rounded-md transition-colors hover:bg-accent hover:text-foreground disabled:pointer-events-none disabled:opacity-30",
);

/** The message the → key or the right arrow sends: the next swipe, or a new one past the last. */
export const nextSwipe = (index: number, message: Message): ChatPageMessage => {
  const at = message.swipe_id ?? 0;
  return at < (message.swipes?.length ?? 0) - 1
    ? ChatPageMessage.PickedSwipe({ index, swipe: at + 1 })
    : ChatPageMessage.AskedReply({ kind: "swipe" });
};

/** The ‹ n / m › of a character's message; past the last swipe of the chat's last message is a new one. */
export const Swipes = (h: H, shown: Shown, controls: Controls) => {
  const { index, message } = shown;
  const count = message.swipes?.length ?? 0;
  const at = message.swipe_id ?? 0;
  const live = actionable(shown, controls);
  const grows = index === controls.last;
  if (count < 2 && !(grows && live)) return undefined;
  return h.div
    .class(cn("mt-1.5 flex items-center justify-end gap-1 text-xs text-muted-foreground"))
    .children(
      h.button
        .class(swipeButton)
        .attrs({ type: "button", "aria-label": "Previous swipe" })
        .disabled(!live || at === 0)
        .on("click", ChatPageMessage.PickedSwipe({ index, swipe: at - 1 }))
        .children(Icon(h, ChevronLeft, "size-4")),
      h.span
        .class(cn("min-w-10 text-center tabular-nums"))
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
