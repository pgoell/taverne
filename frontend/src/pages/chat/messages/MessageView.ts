import { Component, Mount } from "@effect/ui";
import type { Html } from "@effect/ui/html";
import { Effect, Schema, Stream } from "effect";
import { EyeOff } from "lucide";
import { pictureUrl, thumbnailUrl } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import type { ChatPageMessage } from "../actions.ts";
import { actionable, type Controls, Editor, type Shown, Swipes, Toolbar } from "./Controls.ts";
import { authorOf, type Message, sentAt, shownText } from "./Message.ts";
import { Prose } from "./prose/Prose.ts";

type H = Html.H<ChatPageMessage>;

const pill = cn("rounded-full bg-muted px-2 py-0.5 text-[11px] text-muted-foreground");

const initials = (name: string) =>
  name
    .split(/\s+/)
    .slice(0, 2)
    .map((word) => word.charAt(0).toUpperCase())
    .join("");

const Avatar = (h: H, card: string) =>
  h.img
    .class(cn("size-[38px] shrink-0 rounded-full object-cover ring-2 ring-border"))
    .attrs({ src: thumbnailUrl(card), alt: "" });

const Reasoning = (h: H, message: Message, streaming: boolean) => {
  const reasoning = message.extra?.reasoning ?? "";
  if (reasoning === "") return undefined;
  const seconds = Math.round((message.extra?.reasoning_duration ?? 0) / 1000);
  return h.details
    .class(cn("group mb-3 rounded-md border border-border bg-black/25 text-sm"))
    .attr("open", streaming && shownText(message) === "" ? "" : undefined)
    .children(
      h.summary
        .class(cn("cursor-pointer list-none px-3 py-2 text-muted-foreground select-none"))
        .children(
          streaming && shownText(message) === ""
            ? "Thinking…"
            : seconds > 0
              ? `Thought for ${seconds} seconds`
              : "Thoughts",
        ),
      Prose(h, reasoning, "px-3 pb-3 text-muted-foreground"),
    );
};

const Caret = (h: H) =>
  h.span
    .class(cn("ml-0.5 inline-block h-4 w-2 animate-pulse rounded-[1px] bg-primary align-[-2px]"))
    .attr("aria-hidden", "true");

const HiddenPill = (h: H) =>
  h.span
    .class(cn(pill, "inline-flex items-center gap-1"))
    .attr("title", "Kept out of the prompt")
    .children(Icon(h, EyeOff, "size-3"), "hidden");

const editingText = (shown: Shown, controls: Controls) =>
  controls.editing !== null && controls.editing.index === shown.index
    ? controls.editing.text
    : undefined;

const Initials = (h: H, name: string, className: string) =>
  h.div
    .class(
      cn(
        "flex size-[38px] shrink-0 items-center justify-center rounded-full text-sm font-semibold ring-2 ring-border",
        className,
      ),
    )
    .attr("aria-hidden", "true")
    .children(initials(name));

const CharacterMessage = (h: H, portrait: string | undefined, shown: Shown, controls: Controls) => {
  const { message, streaming } = shown;
  const card = authorOf(message) ?? portrait;
  const text = shownText(message);
  const edited = editingText(shown, controls);
  const hidden = message.is_system === true;
  return h.article
    .class(cn("group flex flex-col"))
    .children(
      h.header
        .class(cn("mb-2 flex flex-wrap items-center gap-2.5"))
        .children(
          card === undefined ? Initials(h, message.name, "bg-muted") : Avatar(h, card),
          h.div.children(
            h.div
              .class(cn("flex items-center gap-2 font-semibold"))
              .children(
                message.name,
                message.extra?.token_count !== undefined &&
                  h.span.class(pill).children(`${message.extra.token_count}t`),
                hidden && HiddenPill(h),
              ),
            h.div
              .class(cn("text-xs text-muted-foreground"))
              .children(`#${shown.index} · ${sentAt(message)}`),
          ),
          actionable(shown, controls) &&
            h.div.class(cn("ml-auto max-w-full")).children(Toolbar(h, shown, controls)),
        ),
      h.div
        .class(
          cn(
            "relative min-h-32 overflow-hidden rounded-xl border border-border bg-glass-strong p-4 transition-opacity sm:py-5 sm:pr-52 sm:pl-5",
            hidden && "opacity-55",
          ),
        )
        .children(
          card !== undefined &&
            h.div
              .class(
                cn(
                  "mask-fade-left pointer-events-none absolute inset-y-0 right-0 w-44 bg-cover bg-[center_20%] bg-(image:--picture) opacity-25 sm:w-72 sm:opacity-95",
                ),
              )
              .style({ "--picture": `url("${pictureUrl(card)}")` }),
          h.div
            .class(cn("relative"))
            .children(
              Reasoning(h, message, streaming),
              Prose(
                h,
                text,
                cn("text-[15.5px]", (text === "" || edited !== undefined) && "hidden"),
              ),
              streaming && text === "" && Caret(h),
              edited !== undefined && Editor(h, edited),
            ),
        ),
      Swipes(h, shown, controls),
    );
};

const UserMessage = (h: H, shown: Shown, controls: Controls) => {
  const edited = editingText(shown, controls);
  const hidden = shown.message.is_system === true;
  return h.article
    .class(
      cn(
        "group flex flex-row-reverse flex-wrap items-start gap-x-3 gap-y-1 self-end",
        edited === undefined ? "max-w-[92%] sm:max-w-[75%]" : "w-[92%] sm:w-[75%]",
      ),
    )
    .children(
      Initials(h, shown.message.name, "bg-primary/25"),
      h.div
        .class(
          cn(
            "min-w-0 flex-1 basis-48 rounded-xl border border-primary/20 bg-primary/10 px-4 py-3 transition-opacity",
            hidden && "opacity-55",
          ),
        )
        .children(
          h.div
            .class(cn("mb-1 flex items-center gap-2 text-xs text-muted-foreground"))
            .children(`${shown.message.name} · ${sentAt(shown.message)}`, hidden && HiddenPill(h)),
          Prose(h, shownText(shown.message), cn("text-[15.5px]", edited !== undefined && "hidden")),
          edited !== undefined && Editor(h, edited),
        ),
      actionable(shown, controls) &&
        h.div
          .class(cn("flex w-full justify-end pr-12 sm:w-auto sm:self-center sm:pr-0"))
          .children(Toolbar(h, shown, controls)),
    );
};

const SystemMessage = (h: H, shown: Shown) =>
  h.article
    .class(cn("mx-auto max-w-[80%] text-center text-sm text-muted-foreground"))
    .children(Prose(h, shownText(shown.message)));

/**
 * One message of the chat: a character's on an Echo card with its portrait,
 * the user's as a bubble. A group's message shows the member who wrote it,
 * any other `portrait`.
 */
export const MessageView = (
  h: H,
  portrait: string | undefined,
  shown: Shown,
  controls: Controls,
) =>
  shown.message.extra?.type === "narrator"
    ? SystemMessage(h, shown)
    : shown.message.is_user === true
      ? UserMessage(h, shown, controls)
      : CharacterMessage(h, portrait, shown, controls);

/**
 * Holds the list at its end: on mount, as messages grow, and as the box itself
 * shrinks under something that takes room below it, such as the quick reply
 * bar once its sets have been read.
 */
const ScrollToEnd = Mount.make(
  "ScrollToEnd",
  { args: { size: Schema.Number } },
  (node: HTMLElement, _args, changes) => {
    const pin = () => {
      if (node.scrollHeight - node.scrollTop - node.clientHeight < 240) {
        node.scrollTop = node.scrollHeight;
      }
    };
    return Effect.sync(() => {
      node.scrollTop = node.scrollHeight;
      new ResizeObserver(pin).observe(node);
    }).pipe(
      Effect.andThen(Stream.runForEach(changes, () => Effect.sync(pin))),
      Effect.andThen(Effect.never),
      Effect.as(Component.noop),
    );
  },
);

const sizeOf = (shown: ReadonlyArray<Shown>) =>
  shown.reduce(
    (size, { message }) => size + message.mes.length + (message.extra?.reasoning?.length ?? 0),
    shown.length,
  );

/** The chat's messages in a column that follows the newest while the reader is near the end. */
export const MessageList = (
  h: H,
  shown: ReadonlyArray<Shown>,
  portrait: string | undefined,
  controls: Controls,
) =>
  h.div
    .class(cn("flex-1 overflow-x-hidden overflow-y-auto"))
    .onMount(ScrollToEnd({ size: sizeOf(shown) }))
    .children(
      h.div
        .class(cn("mx-auto flex max-w-[56rem] flex-col gap-6 px-3 py-4 sm:px-7 sm:py-6"))
        .children(...shown.map((message) => MessageView(h, portrait, message, controls))),
    );
