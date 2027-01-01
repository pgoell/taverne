import type { Html } from "@effect/ui/html";
import {
  ArrowLeft,
  ArrowUp,
  BookOpenText,
  Check,
  Info,
  NotebookPen,
  PenLine,
  Plus,
  Repeat,
  ScrollText,
  Search,
  Square,
  X,
} from "lucide";
import type { Chats_Summary } from "../../../api/generated.ts";
import { thumbnailUrl } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { byOwner, type Owner } from "../../../queries/chats/Owner.ts";
import { AppRoute } from "../../../routes.ts";
import { ChatPageMessage } from "../actions.ts";
import { AttachButton } from "../extensions/caption/PictureRow.ts";
import { DrawPicture } from "../extensions/images/Drawing.ts";
import { Microphone } from "../extensions/speech/Dictation.ts";
import { AutoNarration, arrived } from "../extensions/speech/Narrator.ts";
import { FocusAtEnd } from "../messages/controls/Controls.ts";
import { formatCost } from "../messages/Message.ts";
import { type Reply, streaming } from "../messages/reply/Pending.ts";
import { PersonaPicker } from "../persona/Persona.ts";
import { CommandBar } from "../script/CommandBar.ts";
import type { Offer } from "../script/Completion.ts";
import { ComposerBox, touchFirst } from "./ComposerBox.ts";
import { ChatMenuButton } from "./menu/ChatMenu.ts";
import { ChatSwitcher } from "./panels/history/ChatRow.ts";

export const primaryButton =
  "inline-flex h-9 items-center gap-2 rounded-md bg-primary px-4 text-sm font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:opacity-50";

const headerButton =
  "flex shrink-0 items-center gap-1.5 rounded-md px-2 py-1 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground";

/** A chip too small for a thumb: from `sm` it is in the bar, below it in the chat's menu. */
const folded = "max-sm:hidden";

const headerLabel = "hidden @[54rem]:inline";

const NameForm = (h: Html.H<ChatPageMessage>, name: string) =>
  h.form
    .class(cn("flex min-w-0 flex-1 items-center gap-1 sm:grow-0 sm:basis-auto"))
    .on("submit", ChatPageMessage.SubmittedChatName())
    .children(
      h.input
        .class(
          cn(
            "min-w-0 flex-1 sm:w-52 sm:grow-0 sm:basis-auto",
            "h-10 rounded-lg border border-primary/50 bg-input px-2.5 text-base outline-none sm:h-auto sm:rounded-md sm:px-2 sm:py-1 sm:text-xs",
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
        .children(Icon(h, Check, "size-4 sm:size-3.5")),
      h.button
        .class(cn(headerButton, "size-10 justify-center sm:size-auto"))
        .attrs({ type: "button", "aria-label": "Cancel rename", title: "Cancel" })
        .on("click", ChatPageMessage.CancelledChatName())
        .children(Icon(h, X, "size-4 sm:size-3.5")),
    );

const AutoButton = (h: Html.H<ChatPageMessage>, auto: boolean | null) =>
  auto !== null &&
  h.button
    .class(cn(headerButton, !auto && folded, auto && "bg-primary/20 text-foreground"))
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
    .class(
      cn(
        "flex size-9 shrink-0 items-center justify-center rounded-full text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:ml-auto sm:size-auto sm:gap-1.5 sm:rounded-md sm:px-2 sm:py-1 sm:text-xs",
        open && "bg-accent text-foreground",
      ),
    )
    .attrs({
      type: "button",
      "aria-label": "Search in chat",
      "aria-pressed": open ? "true" : "false",
      title: "Search messages in this chat (Ctrl+F)",
    })
    .on("click", ChatPageMessage.ClickedSearch())
    .children(Icon(h, Search, "size-4 sm:size-3.5"));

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

export const Header = (
  h: Html.H<ChatPageMessage>,
  options: {
    /** The card stems of who the chat is with: the character, or a group's members. */
    readonly pictures: ReadonlyArray<string>;
    readonly name: string;
    readonly edit: string;
    readonly chat: string | undefined;
    readonly chats: ReadonlyArray<Chats_Summary>;
    readonly parentChat: string | undefined;
    readonly total: number;
    readonly totalCost: number | undefined;
    readonly showCost: boolean;
    readonly history: boolean;
    readonly searching: boolean;
    readonly inspecting: boolean;
    readonly noting: boolean;
    readonly summarizing: boolean;
    readonly about: boolean;
    readonly renaming: string | null;
    readonly menu: boolean;
    /** Whether a group's auto mode runs, or null in a character's chat, which has none. */
    readonly auto: boolean | null;
  },
) =>
  h.header
    .class(
      cn(
        "@container flex h-14 min-w-0 shrink-0 items-center gap-1 overflow-hidden border-b border-border px-2 sm:gap-2 sm:px-5",
      ),
    )
    .children(
      h.a
        .class(
          cn(
            "flex size-9 shrink-0 items-center justify-center rounded-full text-muted-foreground transition-colors hover:bg-accent hover:text-foreground md:hidden",
          ),
        )
        .attrs({
          href: AppRoute.print(AppRoute.Home()),
          "aria-label": "Back to home",
          title: "Back to home",
        })
        .children(Icon(h, ArrowLeft, "size-5")),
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
                    .class(
                      cn(
                        "size-9 rounded-full object-cover object-top ring-2 ring-border sm:size-8",
                      ),
                    )
                    .attrs({ src: thumbnailUrl(card), alt: "" }),
                ),
            ),
          h.h1
            .class(
              cn(
                "min-w-0 truncate font-semibold",
                options.chats.length > 0 ? "hidden sm:block" : "block text-[15px] sm:text-base",
              ),
            )
            .children(options.name),
        ),
      options.chats.length > 0 &&
        (options.renaming === null
          ? ChatSwitcher(h, {
              ownerName: options.name,
              chat: options.chat,
              chats: options.chats,
              parentChat: options.parentChat,
              open: options.history,
            })
          : NameForm(h, options.renaming)),
      h.button
        .class(
          cn(
            "hidden h-8 shrink-0 items-center justify-center gap-1.5 rounded-md bg-primary/15 px-2.5 text-xs font-medium text-primary transition-colors hover:bg-primary/25 sm:flex",
          ),
        )
        .attrs({ type: "button", "aria-label": "New chat", title: "Start a new chat" })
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
      options.showCost &&
        options.totalCost !== undefined &&
        h.span
          .class(
            cn(
              "shrink-0 rounded-full bg-muted px-2 py-0.5 text-xs whitespace-nowrap text-muted-foreground tabular-nums sm:px-2.5 sm:py-1",
            ),
          )
          .attr("title", `Total cost of this chat: ${formatCost(options.totalCost)}`)
          .children(formatCost(options.totalCost)),
      options.chats.length > 0 && ChatMenuButton(h, options.menu),
    );

/** What the empty box says: a name too long for one line at phone width is left out. */
const placeholderFor = (name: string) => (name.length > 18 ? "Message…" : `Message ${name}…`);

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
  "flex size-9 shrink-0 items-center justify-center rounded-full text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:opacity-40 sm:size-10 sm:rounded-md",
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
    h.div
      .class(
        cn(
          "shrink-0 px-2 pt-1 pb-[max(0.5rem,env(safe-area-inset-bottom))] sm:px-5 sm:pt-0 sm:pb-4",
        ),
      )
      .children(
        h.form
          .class(
            cn(
              "flex flex-wrap items-end gap-1.5 border border-border bg-input p-1.5 focus-within:border-primary/50 sm:gap-2 sm:rounded-2xl sm:p-2 sm:pl-4",
              options.tray ? "rounded-2xl" : "rounded-[24px]",
            ),
          )
          .on("submit", ChatPageMessage.SubmittedDraft())
          .children(
            h.button
              .class(
                cn(tool, "bg-white/[0.05] sm:hidden", options.tray && "bg-accent text-foreground"),
              )
              .attrs({
                type: "button",
                "aria-label": "More",
                "aria-expanded": options.tray ? "true" : "false",
                title: "Persona, picture, voice and more",
              })
              .on("click", ChatPageMessage.ClickedTray())
              .children(
                Icon(h, Plus, cn("size-5 transition-transform", options.tray && "rotate-45"), 2.1),
              ),
            h.textarea
              .class(
                cn(
                  "max-h-40 min-h-9 min-w-0 flex-1 resize-none bg-transparent px-1 py-1.5 text-base leading-6 outline-none [scrollbar-width:none] field-sizing-content placeholder:text-muted-foreground sm:max-h-56 sm:min-h-10 sm:px-0 sm:py-2 sm:text-[15px] [&::-webkit-scrollbar]:hidden",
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
                ChatPageMessage.UpdatedDraft({
                  text: value,
                  caret: selectionStart ?? value.length,
                }),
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
                  "order-first mb-0.5 w-full flex-wrap items-center gap-1.5 border-b border-border/60 px-1 pb-2 sm:contents",
                ),
              )
              .children(
                options.persona !== undefined &&
                  h.div
                    .class(cn("mr-auto min-w-0 sm:order-first sm:mr-0 sm:basis-full"))
                    .children(PersonaPicker(h, { props: options.persona })),
                AttachButton(h, tool),
                AutoNarration(h, arrived(options.reply), (reason) =>
                  ChatPageMessage.FailedChange({ reason }),
                ),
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
                      "flex size-9 shrink-0 items-center justify-center rounded-full border border-destructive/35 bg-destructive/15 text-destructive transition-colors hover:bg-destructive/25 sm:size-10",
                    ),
                  )
                  .attrs({ type: "button", "aria-label": "Stop" })
                  .on("click", ChatPageMessage.ClickedStop())
                  .children(Icon(h, Square, "size-3.5 fill-current"))
              : h.button
                  .class(
                    cn(
                      "flex size-9 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground transition-colors hover:bg-primary/90 disabled:opacity-40 sm:size-10",
                    ),
                  )
                  .attrs({ type: "submit", "aria-label": "Send" })
                  .disabled(!options.ready)
                  .children(Icon(h, ArrowUp, "size-5", 2.6)),
          ),
      ),
  );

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
