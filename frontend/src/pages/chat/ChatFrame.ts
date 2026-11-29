import type { Html } from "@effect/ui/html";
import { Repeat, ScrollText, SendHorizontal, Square } from "lucide";
import type { Chats_Summary } from "../../api/generated.ts";
import { thumbnailUrl } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { ChatPageMessage } from "./actions.ts";

/** The look of the one main button on a page. */
export const primaryButton =
  "inline-flex h-9 items-center gap-2 rounded-md bg-primary px-4 text-sm font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:opacity-50";

/** The bar above a chat: who it is with, which of their chats, and how long it is. */
export const Header = (
  h: Html.H<ChatPageMessage>,
  options: {
    /** The card stems of who the chat is with: the character, or a group's members. */
    readonly pictures: ReadonlyArray<string>;
    readonly name: string;
    readonly chat: string | undefined;
    readonly chats: ReadonlyArray<Chats_Summary>;
    readonly total: number;
    readonly inspecting: boolean;
    /** Whether a group's auto mode runs, or null in a character's chat, which has none. */
    readonly auto: boolean | null;
  },
) =>
  h.header
    .class(cn("flex h-14 shrink-0 items-center gap-2 border-b border-border px-3 sm:gap-3 sm:px-5"))
    .children(
      h.div
        .class(cn("flex shrink-0 -space-x-3"))
        .children(
          ...options.pictures
            .slice(0, 4)
            .map((card) =>
              h.img
                .class(cn("size-8 rounded-full object-cover ring-2 ring-border"))
                .attrs({ src: thumbnailUrl(card), alt: "" }),
            ),
        ),
      h.h1.class(cn("hidden font-semibold sm:block")).children(options.name),
      options.chats.length > 0 &&
        h.select
          .class(
            cn(
              "min-w-0 flex-1 truncate rounded-md border border-border bg-input px-2 py-1 text-xs text-muted-foreground sm:max-w-72 sm:flex-none",
            ),
          )
          .attr("aria-label", "Chat")
          .value(options.chat ?? "")
          .on("change", ({ value }) => ChatPageMessage.PickedChat({ chat: value }))
          .children(
            ...options.chats.map((chat) => h.option.attr("value", chat.name).children(chat.name)),
          ),
      h.button
        .class(
          cn(
            "rounded-md px-2 py-1 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
          ),
        )
        .attr("type", "button")
        .on("click", ChatPageMessage.ClickedNewChat())
        .children("New chat"),
      options.auto !== null &&
        h.button
          .class(
            cn(
              "flex items-center gap-1.5 rounded-md px-2 py-1 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
              options.auto && "bg-primary/20 text-foreground",
            ),
          )
          .attrs({
            type: "button",
            "aria-label": "Auto mode",
            "aria-pressed": options.auto ? "true" : "false",
            title: "Let the members keep talking among themselves",
          })
          .on("click", ChatPageMessage.ClickedAuto())
          .children(
            Icon(h, Repeat, cn("size-3.5", options.auto && "animate-spin [animation-duration:3s]")),
            h.span.class(cn("hidden sm:inline")).children("Auto"),
          ),
      h.button
        .class(
          cn(
            "ml-auto flex items-center gap-1.5 rounded-md px-2 py-1 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
            options.inspecting && "bg-accent text-foreground",
          ),
        )
        .attrs({
          type: "button",
          "aria-label": "Prompt",
          "aria-pressed": options.inspecting ? "true" : "false",
          title: "See the prompt the next reply would be sent",
        })
        .on("click", ChatPageMessage.ClickedInspect())
        .children(
          Icon(h, ScrollText, "size-3.5"),
          h.span.class(cn("hidden sm:inline")).children("Prompt"),
        ),
      h.span
        .class(
          cn("hidden rounded-full bg-muted px-2.5 py-1 text-xs text-muted-foreground sm:inline"),
        )
        .children(`${options.total} ${options.total === 1 ? "message" : "messages"}`),
    );

/** The box a person writes the next message in, which turns into Stop while a reply streams. */
export const Composer = (
  h: Html.H<ChatPageMessage>,
  options: {
    readonly name: string;
    readonly draft: string;
    readonly streaming: boolean;
    readonly ready: boolean;
  },
) =>
  h.form
    .class(
      cn(
        "mx-2 mb-2 flex items-end gap-2 rounded-2xl sm:mx-5 sm:mb-4 border border-border bg-input py-2 pr-2 pl-4 focus-within:border-primary/50",
      ),
    )
    .on("submit", ChatPageMessage.SubmittedDraft())
    .children(
      h.textarea
        .class(
          cn(
            "max-h-56 min-h-10 flex-1 resize-none bg-transparent py-2 text-[15px] leading-6 outline-none placeholder:text-muted-foreground",
          ),
        )
        .attrs({
          "aria-label": "Message",
          placeholder: `Message ${options.name}…`,
          rows: String(Math.min(8, Math.max(1, options.draft.split("\n").length))),
        })
        .value(options.draft)
        .on("input", ({ value }) => ChatPageMessage.UpdatedDraft({ text: value }))
        .on(
          "keydown",
          ({ key, shift, composing }) =>
            key === "Enter" && !shift && !composing ? ChatPageMessage.SubmittedDraft() : undefined,
          { preventDefault: true },
        ),
      options.streaming
        ? h.button
            .class(
              cn(
                "flex size-10 items-center justify-center rounded-xl bg-foreground text-background transition-opacity hover:opacity-90",
              ),
            )
            .attrs({ type: "button", "aria-label": "Stop" })
            .on("click", ChatPageMessage.ClickedStop())
            .children(Icon(h, Square, "size-4 fill-current"))
        : h.button
            .class(
              cn(
                "flex size-10 items-center justify-center rounded-xl bg-primary text-primary-foreground transition-colors hover:bg-primary/90 disabled:opacity-40",
              ),
            )
            .attrs({ type: "submit", "aria-label": "Send" })
            .disabled(!options.ready)
            .children(Icon(h, SendHorizontal)),
    );

/** What a chat page shows before its character or group has any chat. */
export const NoChats = (h: Html.H<ChatPageMessage>) =>
  h.div
    .class(cn("m-auto flex flex-col items-center gap-3"))
    .children(
      h.p.class(cn("text-muted-foreground")).children("No chats here yet."),
      h.button
        .class(cn(primaryButton))
        .attr("type", "button")
        .on("click", ChatPageMessage.ClickedNewChat())
        .children("Start a chat"),
    );
