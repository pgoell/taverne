import type { Html } from "@effect/ui/html";
import {
  Check,
  Info,
  Pencil,
  Plus,
  Repeat,
  ScrollText,
  SendHorizontal,
  Square,
  Trash2,
} from "lucide";
import type { Chats_Summary } from "../../api/generated.ts";
import { thumbnailUrl } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { ChatPageMessage } from "./actions.ts";
import { Microphone } from "./extensions/speech/Dictation.ts";
import { AutoNarration, arrived } from "./extensions/speech/Narrator.ts";
import { FocusAtEnd } from "./messages/Controls.ts";
import { type Reply, streaming } from "./messages/Pending.ts";
import { CommandBar, PlaceCaret } from "./script/CommandBar.ts";
import type { Offer } from "./script/Completion.ts";

/** The look of the one main button on a page. */
export const primaryButton =
  "inline-flex h-9 items-center gap-2 rounded-md bg-primary px-4 text-sm font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:opacity-50";

/**
 * SillyTavern's "Send on Enter: Auto": a phone or tablet keyboard's Enter
 * starts a new line and only the Send button sends.
 */
const touchFirst = () =>
  globalThis.matchMedia?.("(hover: none) and (pointer: coarse)").matches ?? false;

const headerButton =
  "flex shrink-0 items-center gap-1.5 rounded-md px-2 py-1 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground";

const ChatPicker = (
  h: Html.H<ChatPageMessage>,
  chat: string | undefined,
  chats: ReadonlyArray<Chats_Summary>,
  confirmingDelete: boolean,
) =>
  h.div.class(cn("flex min-w-0 flex-1 items-center gap-1 sm:flex-none")).children(
    h.select
      .class(
        cn(
          "min-w-0 flex-1 truncate rounded-md border border-border bg-input px-2 py-1 text-xs text-muted-foreground sm:w-72 sm:flex-none",
        ),
      )
      .attr("aria-label", "Chat")
      .value(chat ?? "")
      .on("change", ({ value }) => ChatPageMessage.PickedChat({ chat: value }))
      .children(...chats.map((one) => h.option.attr("value", one.name).children(one.name))),
    h.button
      .class(cn(headerButton))
      .attrs({ type: "button", "aria-label": "Rename chat", title: "Rename chat" })
      .on("click", ChatPageMessage.ClickedRenameChat())
      .children(Icon(h, Pencil, "size-3.5")),
    h.button
      .class(
        cn(
          headerButton,
          "hover:text-destructive",
          confirmingDelete && "bg-destructive/15 text-destructive",
        ),
      )
      .attrs({
        type: "button",
        "aria-label": confirmingDelete ? "Click again to delete this chat" : "Delete chat",
        title: confirmingDelete ? "Click again to delete this chat" : "Delete chat",
      })
      .on("click", ChatPageMessage.ClickedDeleteChat())
      .children(
        Icon(h, Trash2, "size-3.5"),
        confirmingDelete && h.span.class(cn("hidden sm:inline")).children("Delete?"),
      ),
  );

const NameForm = (h: Html.H<ChatPageMessage>, name: string) =>
  h.form
    .class(cn("flex min-w-0 flex-1 items-center gap-1 sm:flex-none"))
    .on("submit", ChatPageMessage.SubmittedChatName())
    .children(
      h.input
        .class(
          cn(
            "min-w-0 flex-1 rounded-md border border-primary/50 bg-input px-2 py-1 text-xs outline-none sm:w-72 sm:flex-none",
          ),
        )
        .attr("aria-label", "Chat name")
        .onMount(FocusAtEnd({}))
        .value(name)
        .on("input", ({ value }) => ChatPageMessage.UpdatedChatName({ text: value }))
        .on("keydown", ({ key }) =>
          key === "Escape" ? ChatPageMessage.CancelledChatName() : undefined,
        ),
      h.button
        .class(cn(headerButton))
        .attrs({ type: "submit", "aria-label": "Save name", title: "Save name" })
        .children(Icon(h, Check, "size-3.5")),
    );

/** The bar above a chat: who it is with, which of their chats, and how long it is. */
export const Header = (
  h: Html.H<ChatPageMessage>,
  options: {
    /** The card stems of who the chat is with: the character, or a group's members. */
    readonly pictures: ReadonlyArray<string>;
    readonly name: string;
    /** The page that edits the character or the group. */
    readonly edit: string;
    readonly chat: string | undefined;
    readonly chats: ReadonlyArray<Chats_Summary>;
    readonly total: number;
    readonly inspecting: boolean;
    readonly about: boolean;
    readonly renaming: string | null;
    readonly confirmingDelete: boolean;
    /** Whether a group's auto mode runs, or null in a character's chat, which has none. */
    readonly auto: boolean | null;
  },
) =>
  h.header
    .class(cn("flex h-14 shrink-0 items-center gap-2 border-b border-border px-3 sm:gap-3 sm:px-5"))
    .children(
      h.a
        .class(cn("flex shrink-0 items-center gap-3 rounded-full hover:text-primary"))
        .attrs({ href: options.edit, title: `Edit ${options.name}` })
        .children(
          h.span
            .class(cn("flex -space-x-3"))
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
        ),
      options.chats.length > 0 &&
        (options.renaming === null
          ? ChatPicker(h, options.chat, options.chats, options.confirmingDelete)
          : NameForm(h, options.renaming)),
      h.button
        .class(cn(headerButton))
        .attrs({ type: "button", "aria-label": "New chat", title: "New chat" })
        .on("click", ChatPageMessage.ClickedNewChat())
        .children(
          Icon(h, Plus, "size-3.5"),
          h.span.class(cn("hidden sm:inline")).children("New chat"),
        ),
      options.auto !== null &&
        h.button
          .class(cn(headerButton, options.auto && "bg-primary/20 text-foreground"))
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
      h.button
        .class(
          cn(
            "flex items-center gap-1.5 rounded-md px-2 py-1 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground xl:hidden",
            options.about && "bg-accent text-foreground",
          ),
        )
        .attrs({
          type: "button",
          "aria-label": "About",
          "aria-pressed": options.about ? "true" : "false",
          title:
            options.auto === null
              ? "The character's description, tags and lorebook"
              : "The group's members",
        })
        .on("click", ChatPageMessage.ClickedAbout())
        .children(
          Icon(h, Info, "size-3.5"),
          h.span.class(cn("hidden sm:inline")).children("About"),
        ),
      h.span
        .class(
          cn(
            "hidden rounded-full bg-muted px-2.5 py-1 text-xs whitespace-nowrap text-muted-foreground sm:inline",
          ),
        )
        .children(`${options.total} ${options.total === 1 ? "message" : "messages"}`),
    );

/** The box a person writes the next message in, which turns into Stop while a reply streams. */
/** What a key in the composer does: an open completion list takes it first. */
const typed = (
  options: { readonly offer: Offer | null; readonly picked: number },
  pressed: { readonly key: string; readonly shift: boolean; readonly composing: boolean },
) => {
  const enter = pressed.key === "Enter" && !pressed.shift && !pressed.composing;
  if (options.offer !== null) {
    if (pressed.key === "ArrowUp") return ChatPageMessage.MovedCompletion({ by: -1 });
    if (pressed.key === "ArrowDown") return ChatPageMessage.MovedCompletion({ by: 1 });
    if (pressed.key === "Tab" || enter)
      return ChatPageMessage.TookCompletion({ index: options.picked });
    if (pressed.key === "Escape") return ChatPageMessage.ClosedCompletion();
  }
  return enter && !touchFirst() ? ChatPageMessage.SubmittedDraft() : undefined;
};

export const Composer = (
  h: Html.H<ChatPageMessage>,
  options: {
    readonly name: string;
    readonly draft: string;
    readonly ready: boolean;
    /** The reply on screen: stopped while it streams, read aloud once it has arrived. */
    readonly reply: Reply | null;
    /** What the command input offers, or null when it offers nothing. */
    readonly offer: Offer | null;
    readonly picked: number;
    /** Where the last completion taken left the caret, which the box restores. */
    readonly placed: { readonly at: number; readonly step: number };
  },
) =>
  h.div.class(cn("contents")).children(
    options.offer !== null &&
      CommandBar(h, options.offer, options.picked, (index) =>
        ChatPageMessage.TookCompletion({ index }),
      ),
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
          .onMount(PlaceCaret(options.placed))
          .on("input", ({ value, selectionStart }) =>
            ChatPageMessage.UpdatedDraft({ text: value, caret: selectionStart ?? value.length }),
          )
          .on("selectionchange", ({ selectionStart }) =>
            selectionStart === null
              ? undefined
              : ChatPageMessage.MovedCaret({ at: selectionStart }),
          )
          .on("keydown", (key) => typed(options, key), { preventDefault: true }),
        AutoNarration(h, arrived(options.reply)),
        Microphone(h, options.draft, (draft) =>
          ChatPageMessage.UpdatedDraft({ text: draft, caret: draft.length }),
        ),
        streaming(options.reply)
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
      ),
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
