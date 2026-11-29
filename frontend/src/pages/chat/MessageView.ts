import type { Html } from "@effect/ui/html";
import { ChevronLeft, ChevronRight } from "lucide";
import { pictureUrl, thumbnailUrl } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { type Message, sentAt, shownText } from "./Message.ts";
import { Prose } from "./Prose.ts";

/** A message as the chat draws it, live while it streams. */
export interface Shown {
  readonly key: string;
  readonly index: number;
  readonly message: Message;
  readonly streaming: boolean;
}

const pill = cn("rounded-full bg-muted px-2 py-0.5 text-[11px] text-muted-foreground");

const initials = (name: string) =>
  name
    .split(/\s+/)
    .slice(0, 2)
    .map((word) => word.charAt(0).toUpperCase())
    .join("");

const Avatar = <M>(h: Html.H<M>, card: string) =>
  h.img
    .class(cn("size-[38px] shrink-0 rounded-full object-cover ring-2 ring-border"))
    .attrs({ src: thumbnailUrl(card), alt: "" });

const Reasoning = <M>(h: Html.H<M>, message: Message, streaming: boolean) => {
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

const Swipes = <M>(h: Html.H<M>, message: Message) => {
  const count = message.swipes?.length ?? 0;
  if (count < 2) return undefined;
  return h.div
    .class(cn("mt-1.5 flex items-center justify-end gap-3 text-xs text-muted-foreground"))
    .children(
      Icon(h, ChevronLeft, "size-4"),
      `${(message.swipe_id ?? 0) + 1} / ${count}`,
      Icon(h, ChevronRight, "size-4"),
    );
};

const Caret = <M>(h: Html.H<M>) =>
  h.span
    .class(cn("ml-0.5 inline-block h-4 w-2 animate-pulse rounded-[1px] bg-primary align-[-2px]"))
    .attr("aria-hidden", "true");

const CharacterMessage = <M>(h: Html.H<M>, card: string, shown: Shown) => {
  const { message, streaming } = shown;
  const text = shownText(message);
  return h.article
    .class(cn("flex flex-col"))
    .children(
      h.header
        .class(cn("mb-2 flex items-center gap-2.5"))
        .children(
          Avatar(h, card),
          h.div.children(
            h.div
              .class(cn("flex items-center gap-2 font-semibold"))
              .children(
                message.name,
                message.extra?.token_count !== undefined &&
                  h.span.class(pill).children(`${message.extra.token_count}t`),
              ),
            h.div
              .class(cn("text-xs text-muted-foreground"))
              .children(`#${shown.index} · ${sentAt(message)}`),
          ),
        ),
      h.div
        .class(
          cn(
            "relative min-h-32 overflow-hidden rounded-xl border border-border bg-glass-strong py-5 pr-52 pl-5",
          ),
        )
        .children(
          h.div
            .class(
              cn(
                "mask-fade-left pointer-events-none absolute inset-y-0 right-0 w-72 bg-cover bg-[center_20%] bg-(image:--picture) opacity-95",
              ),
            )
            .style({ "--picture": `url("${pictureUrl(card)}")` }),
          h.div
            .class(cn("relative"))
            .children(
              Reasoning(h, message, streaming),
              text !== "" && Prose(h, text, "text-[15.5px]"),
              streaming && text === "" && Caret(h),
            ),
        ),
      Swipes(h, message),
    );
};

const UserMessage = <M>(h: Html.H<M>, shown: Shown) =>
  h.article
    .class(cn("flex max-w-[75%] flex-row-reverse gap-3 self-end"))
    .children(
      h.div
        .class(
          cn(
            "flex size-[38px] shrink-0 items-center justify-center rounded-full bg-primary/25 text-sm font-semibold ring-2 ring-border",
          ),
        )
        .attr("aria-hidden", "true")
        .children(initials(shown.message.name)),
      h.div
        .class(cn("rounded-xl border border-primary/20 bg-primary/10 px-4 py-3"))
        .children(
          h.div
            .class(cn("mb-1 text-xs text-muted-foreground"))
            .children(`${shown.message.name} · ${sentAt(shown.message)}`),
          Prose(h, shownText(shown.message), "text-[15.5px]"),
        ),
    );

const SystemMessage = <M>(h: Html.H<M>, shown: Shown) =>
  h.article
    .class(cn("mx-auto max-w-[80%] text-center text-sm text-muted-foreground"))
    .children(Prose(h, shownText(shown.message)));

/** One message of the chat: the character's on an Echo card with its portrait, the user's as a bubble. */
export const MessageView = <M>(h: Html.H<M>, card: string, shown: Shown) =>
  shown.message.is_system === true
    ? SystemMessage(h, shown)
    : shown.message.is_user === true
      ? UserMessage(h, shown)
      : CharacterMessage(h, card, shown);
