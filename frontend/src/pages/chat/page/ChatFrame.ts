import type { Html } from "@effect/ui/html";
import {
  BookOpenText,
  Check,
  CornerLeftUp,
  Info,
  NotebookPen,
  Pencil,
  PenLine,
  Plus,
  Repeat,
  ScrollText,
  Search,
  SendHorizontal,
  Square,
  Trash2,
} from "lucide";
import type { Chats_Summary } from "../../../api/generated.ts";
import { thumbnailUrl } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { byOwner, type Owner } from "../../../queries/chats/Owner.ts";
import { ChatPageMessage } from "../actions.ts";
import { AttachButton } from "../extensions/caption/PictureRow.ts";
import { DrawPicture } from "../extensions/images/Drawing.ts";
import { Microphone } from "../extensions/speech/Dictation.ts";
import { AutoNarration, arrived } from "../extensions/speech/Narrator.ts";
import { FocusAtEnd } from "../messages/Controls.ts";
import { type Reply, streaming } from "../messages/reply/Pending.ts";
import { PersonaPicker } from "../persona/Persona.ts";
import { CommandBar } from "../script/CommandBar.ts";
import type { Offer } from "../script/Completion.ts";
import { ComposerBox } from "./ComposerBox.ts";
import { ChatMenuButton } from "./menu/ChatMenu.ts";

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

/** A chip too small for a thumb: from `sm` it is in the bar, below it in the chat's menu. */
const folded = "max-sm:hidden";

/** Button text label shown once the header container has enough width to fit every chip cleanly. */
const headerLabel = "hidden @[54rem]:inline";

/**
 * How wide the chat's name may grow, and how it gives that width back: it
 * fills a phone's bar, where nothing else but the portrait and the menu is
 * left, and from `sm` it truncates inside the picker without crowding the
 * buttons beside it.
 */
const nameWidth = "min-w-0 flex-1 sm:w-36 sm:max-w-52 @[64rem]:w-52";

const forkPattern = /^(.*) - (Branch|Checkpoint) #(\d+)$/;

/** Formats a chat name in the picker, indenting branches and checkpoints visually. */
const chatOptionLabel = (name: string) => {
  const match = forkPattern.exec(name);
  return match === null ? name : `↳ ${match[2]} #${match[3]} · ${match[1]}`;
};

const ChatPicker = (
  h: Html.H<ChatPageMessage>,
  chat: string | undefined,
  chats: ReadonlyArray<Chats_Summary>,
  parentChat: string | undefined,
  confirmingDelete: boolean,
) =>
  h.div
    .class(cn("flex min-w-0 flex-1 items-center gap-1 sm:min-w-36 sm:grow-0 sm:basis-auto"))
    .children(
      h.select
        .class(
          cn(
            nameWidth,
            "h-10 truncate rounded-lg border border-border bg-input px-2 text-sm text-foreground sm:h-auto sm:rounded-md sm:py-1 sm:text-xs sm:text-muted-foreground",
          ),
        )
        .attr("aria-label", "Chat")
        .value(chat ?? "")
        .on("change", ({ value }) => ChatPageMessage.PickedChat({ chat: value }))
        .children(
          ...chats.map((one) =>
            h.option.attr("value", one.name).children(chatOptionLabel(one.name)),
          ),
        ),
      parentChat !== undefined &&
        chats.some((one) => one.name === parentChat) &&
        h.button
          .class(cn(headerButton, folded))
          .attrs({
            type: "button",
            "aria-label": `Back to ${parentChat}`,
            title: `Parent chat: ${parentChat}`,
          })
          .on("click", ChatPageMessage.PickedChat({ chat: parentChat }))
          .children(Icon(h, CornerLeftUp, "size-3.5")),
      h.button
        .class(cn(headerButton, folded))
        .attrs({ type: "button", "aria-label": "Rename chat", title: "Rename chat" })
        .on("click", ChatPageMessage.ClickedRenameChat())
        .children(Icon(h, Pencil, "size-3.5")),
      h.button
        .class(
          cn(
            headerButton,
            folded,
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
    .class(cn("flex min-w-0 flex-1 items-center gap-1 sm:grow-0 sm:basis-auto"))
    .on("submit", ChatPageMessage.SubmittedChatName())
    .children(
      h.input
        .class(
          cn(
            nameWidth,
            "h-10 rounded-lg border border-primary/50 bg-input px-2 text-sm outline-none sm:h-auto sm:rounded-md sm:py-1 sm:text-xs",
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
        .class(cn(headerButton, "size-10 justify-center sm:size-auto"))
        .attrs({ type: "submit", "aria-label": "Save name", title: "Save name" })
        .children(Icon(h, Check, "size-3.5")),
    );

const AutoButton = (h: Html.H<ChatPageMessage>, auto: boolean | null) =>
  auto !== null &&
  h.button
    .class(cn(headerButton, folded, auto && "bg-primary/20 text-foreground"))
    .attrs({
      type: "button",
      "aria-label": "Auto mode",
      "aria-pressed": auto ? "true" : "false",
      title: "Let the members keep talking among themselves",
    })
    .on("click", ChatPageMessage.ClickedAuto())
    .children(
      Icon(h, Repeat, cn("size-3.5", auto && "animate-spin [animation-duration:3s]")),
      h.span.class(cn(headerLabel)).children("Auto"),
    );

const SearchButton = (h: Html.H<ChatPageMessage>, chat: string | undefined, open: boolean) =>
  chat !== undefined &&
  h.button
    .class(cn(headerButton, folded, "ml-auto", open && "bg-accent text-foreground"))
    .attrs({
      type: "button",
      "aria-label": "Search in chat",
      "aria-pressed": open ? "true" : "false",
      title: "Search messages in this chat (Ctrl+F)",
    })
    .on("click", ChatPageMessage.ClickedSearch())
    .children(Icon(h, Search, "size-3.5"));

const HeaderToggle = (
  h: Html.H<ChatPageMessage>,
  options: {
    readonly icon: Parameters<typeof Icon>[1];
    readonly label: string;
    readonly ariaLabel?: string;
    readonly title: string;
    readonly active: boolean;
    readonly extraClass?: string;
    readonly onClick: ChatPageMessage;
  },
) =>
  h.button
    .class(
      cn(headerButton, folded, options.extraClass, options.active && "bg-accent text-foreground"),
    )
    .attrs({
      type: "button",
      "aria-label": options.ariaLabel ?? options.label,
      "aria-pressed": options.active ? "true" : "false",
      title: options.title,
    })
    .on("click", options.onClick)
    .children(
      Icon(h, options.icon, "size-3.5"),
      h.span.class(cn(headerLabel)).children(options.label),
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
    readonly parentChat: string | undefined;
    readonly total: number;
    readonly searching: boolean;
    readonly inspecting: boolean;
    readonly noting: boolean;
    readonly summarizing: boolean;
    readonly about: boolean;
    readonly renaming: string | null;
    readonly confirmingDelete: boolean;
    readonly menu: boolean;
    /** Whether a group's auto mode runs, or null in a character's chat, which has none. */
    readonly auto: boolean | null;
  },
) =>
  h.header
    .class(
      cn(
        "@container flex h-14 min-w-0 shrink-0 items-center gap-1.5 overflow-hidden border-b border-border px-3 sm:gap-2 sm:px-5",
      ),
    )
    .children(
      h.a
        .class(
          cn(
            "flex min-w-0 shrink items-center gap-2.5 rounded-full hover:text-primary sm:max-w-44 @[64rem]:max-w-60",
          ),
        )
        .attrs({ href: options.edit, title: `Edit ${options.name}` })
        .children(
          h.span
            .class(cn("flex shrink-0 -space-x-3"))
            .children(
              ...options.pictures
                .slice(0, 4)
                .map((card) =>
                  h.img
                    .class(cn("size-10 rounded-full object-cover ring-2 ring-border sm:size-8"))
                    .attrs({ src: thumbnailUrl(card), alt: "" }),
                ),
            ),
          h.h1.class(cn("hidden min-w-0 truncate font-semibold sm:block")).children(options.name),
        ),
      options.chats.length > 0 &&
        (options.renaming === null
          ? ChatPicker(h, options.chat, options.chats, options.parentChat, options.confirmingDelete)
          : NameForm(h, options.renaming)),
      h.button
        .class(cn(headerButton, folded))
        .attrs({ type: "button", "aria-label": "New chat", title: "New chat" })
        .on("click", ChatPageMessage.ClickedNewChat())
        .children(Icon(h, Plus, "size-3.5"), h.span.class(cn(headerLabel)).children("New chat")),
      AutoButton(h, options.auto),
      SearchButton(h, options.chat, options.searching),
      HeaderToggle(h, {
        icon: ScrollText,
        label: "Prompt",
        title: "See the prompt the next reply would be sent",
        active: options.inspecting,
        ...(options.chat === undefined ? { extraClass: "ml-auto" } : {}),
        onClick: ChatPageMessage.ClickedInspect(),
      }),
      HeaderToggle(h, {
        icon: NotebookPen,
        label: "Note",
        ariaLabel: "Author's note",
        title: "Set the note this chat sends with every prompt",
        active: options.noting,
        onClick: ChatPageMessage.ClickedNote(),
      }),
      options.chat !== undefined &&
        HeaderToggle(h, {
          icon: BookOpenText,
          label: "Summary",
          title: "The running summary of this chat",
          active: options.summarizing,
          onClick: ChatPageMessage.ClickedSummary(),
        }),
      HeaderToggle(h, {
        icon: Info,
        label: "About",
        title:
          options.auto === null
            ? "The character's description, tags and lorebook"
            : "The group's members",
        active: options.about,
        extraClass: "xl:hidden",
        onClick: ChatPageMessage.ClickedAbout(),
      }),
      h.span
        .class(
          cn(
            "hidden shrink-0 rounded-full bg-muted px-2.5 py-1 text-xs whitespace-nowrap text-muted-foreground @[44rem]:inline",
          ),
        )
        .children(`${options.total} ${options.total === 1 ? "message" : "messages"}`),
      options.chats.length > 0 && ChatMenuButton(h, options.menu),
    );

/** What the empty box says: a name too long for one line at phone width is left out. */
const placeholderFor = (name: string) => (name.length > 18 ? "Message…" : `Message ${name}…`);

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

const tool = cn(
  "flex size-10 shrink-0 items-center justify-center rounded-sm text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:opacity-40",
);

/**
 * The box a person writes the next message in, which turns into Stop while a
 * reply streams. Below `sm` the tools beside it fold into a tray behind a "+"
 * so that the box keeps most of a phone's width.
 */
export const Composer = (
  h: Html.H<ChatPageMessage>,
  options: {
    /** The chat to lock a persona to, or nothing where no route locks one: a group's chat. */
    readonly persona:
      | { readonly card: string; readonly chat: string; readonly locked: string | null }
      | undefined;
    readonly name: string;
    readonly draft: string;
    /** Whether a turn is being written into the draft, or null where the server writes none. */
    readonly impersonating: boolean | null;
    /** The reply on screen: stopped while it streams, read aloud once it has arrived. */
    readonly reply: Reply | null;
    /** Whether a reply this page did not stream, or no longer streams, is arriving; it can be stopped too. */
    readonly elsewhere: boolean;
    readonly ready: boolean;
    /** The chat a picture would be drawn into: a group's chat draws none. */
    readonly owner: Owner;
    readonly chat: string | undefined;
    /** What the command input offers, or null when it offers nothing. */
    readonly offer: Offer | null;
    readonly picked: number;
    /** Where the last completion taken left the caret, which the box restores. */
    readonly placed: { readonly at: number; readonly step: number };
    /** Whether the tray of tools beside the box is open; it only folds away below `sm`. */
    readonly tray: boolean;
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
          "mx-2 mb-2 flex flex-wrap items-end gap-2 rounded-2xl sm:mx-5 sm:mb-4 border border-border bg-input p-2 sm:pl-4 focus-within:border-primary/50",
        ),
      )
      .on("submit", ChatPageMessage.SubmittedDraft())
      .children(
        h.button
          .class(cn(tool, "sm:hidden", options.tray && "bg-accent text-foreground"))
          .attrs({
            type: "button",
            "aria-label": "More",
            "aria-expanded": options.tray ? "true" : "false",
            title: "Persona, picture, voice and more",
          })
          .on("click", ChatPageMessage.ClickedTray())
          .children(Icon(h, Plus, cn("size-5 transition-transform", options.tray && "rotate-45"))),
        h.textarea
          .class(
            cn(
              "max-h-40 min-h-10 min-w-0 flex-1 resize-none bg-transparent py-2 text-[15px] leading-6 outline-none [scrollbar-width:none] field-sizing-content placeholder:text-muted-foreground sm:max-h-56 [&::-webkit-scrollbar]:hidden",
            ),
          )
          .attrs({
            "aria-label": "Message",
            placeholder: placeholderFor(options.name),
            rows: "1",
          })
          .value(options.draft)
          .onMount(ComposerBox({ ...options.placed, draft: options.draft }))
          .on("input", ({ value, selectionStart }) =>
            ChatPageMessage.UpdatedDraft({ text: value, caret: selectionStart ?? value.length }),
          )
          .on("selectionchange", ({ selectionStart }) =>
            selectionStart === null
              ? undefined
              : ChatPageMessage.MovedCaret({ at: selectionStart }),
          )
          .on("keydown", (key) => typed(options, key), { preventDefault: true }),
        h.div
          .class(
            cn(
              options.tray ? "flex" : "hidden",
              "order-first w-full flex-wrap items-center gap-1 sm:contents",
            ),
          )
          .children(
            options.persona !== undefined &&
              h.div
                .class(cn("mr-auto min-w-0 sm:order-first sm:mr-0 sm:basis-full"))
                .children(PersonaPicker(h, { props: options.persona })),
            AttachButton(h, tool),
            AutoNarration(h, arrived(options.reply)),
            DrawPicture(h, {
              card: byOwner<string | null>(options.owner, {
                card: (card) => card,
                group: () => null,
              }),
              chat: options.chat ?? null,
            }),
            Microphone(h, options.draft, (draft) =>
              ChatPageMessage.UpdatedDraft({ text: draft, caret: draft.length }),
            ),
            options.impersonating !== null &&
              h.button
                .class(cn(tool, options.impersonating && "bg-accent text-foreground"))
                .attrs({
                  type: "button",
                  "aria-label": "Impersonate",
                  title: "Write my turn for me, into the box",
                })
                .disabled(!options.ready || streaming(options.reply) || options.impersonating)
                .on("click", ChatPageMessage.ClickedImpersonate())
                .children(Icon(h, PenLine, "size-[18px]")),
          ),
        streaming(options.reply) || options.impersonating === true || options.elsewhere
          ? h.button
              .class(
                cn(
                  "flex size-10 shrink-0 items-center justify-center rounded-sm bg-foreground text-background transition-opacity hover:opacity-90",
                ),
              )
              .attrs({ type: "button", "aria-label": "Stop" })
              .on("click", ChatPageMessage.ClickedStop())
              .children(Icon(h, Square, "size-4 fill-current"))
          : h.button
              .class(
                cn(
                  "flex size-10 shrink-0 items-center justify-center rounded-sm bg-primary text-primary-foreground transition-colors hover:bg-primary/90 disabled:opacity-40",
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
