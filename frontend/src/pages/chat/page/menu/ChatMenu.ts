import type { Html } from "@effect/ui/html";
import {
  BookOpenText,
  EllipsisVertical,
  FileJson,
  FileText,
  FileUp,
  History,
  type IconNode,
  Info,
  NotebookPen,
  Palette,
  Pencil,
  Repeat,
  ScrollText,
  Search,
  Trash2,
  Wallpaper,
} from "lucide";
import { cn } from "../../../../components/ui/cn.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import type { MessageLook } from "../../../../queries/settings/media/ReadMessageLook.ts";
import { ChatPageMessage } from "../../actions.ts";
import { exportUrl, type Form } from "./background.ts";
import { ProfileSwitcher } from "./ProfileSwitcher.ts";

type H = Html.H<ChatPageMessage>;

const item = cn(
  "flex h-10 w-full items-center gap-2.5 rounded-md px-2.5 text-left text-sm text-foreground transition-colors hover:bg-accent",
);

/** The button in the chat's header that opens the menu. */
export const ChatMenuButton = (h: H, open: boolean) =>
  h.button
    .class(
      cn(
        "flex size-10 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-8 sm:rounded-md",
        open && "bg-accent text-foreground",
      ),
    )
    .attrs({
      type: "button",
      "aria-label": "Chat menu",
      "aria-expanded": open ? "true" : "false",
      title: "The chat's actions, its background and its export",
    })
    .on("click", ChatPageMessage.ClickedMenu())
    .children(Icon(h, EllipsisVertical, "size-4"));

/**
 * One export as a link the browser itself follows. `download` is what keeps it
 * out of the router: a click on a same-origin anchor whose href parses as a
 * route is turned into a navigation, and `AppRoute`'s `/*` parses every path,
 * so without it the app would route to Not Found instead of downloading. The
 * attribute carries no file name, so the one the server sends in
 * `Content-Disposition` is the one the file gets.
 */
const Download = (h: H, card: string, chat: string, form: Form, icon: IconNode, label: string) =>
  h.a
    .class(cn(item))
    .attrs({
      href: exportUrl(card, chat, form),
      download: "",
      title: `Download this chat as ${label}`,
    })
    .on("click", ChatPageMessage.ClickedExport())
    .children(Icon(h, icon, "size-4 text-muted-foreground"), label);

/** One action of the chat, said in full and tapped with a thumb. */
const Row = (
  h: H,
  options: {
    readonly icon: IconNode;
    readonly label: string;
    readonly message: ChatPageMessage;
    readonly on?: boolean | undefined;
  },
) =>
  h.button
    .class(cn(item, options.on === true && "bg-accent"))
    .attrs({
      type: "button",
      ...(options.on === undefined ? {} : { "aria-pressed": options.on ? "true" : "false" }),
    })
    .on("click", options.message)
    .children(Icon(h, options.icon, "size-4 text-muted-foreground"), options.label);

/**
 * The actions the header has no room for at a phone's width: there the bar
 * holds the portrait, the chat and this menu alone, and from `sm` the same
 * actions are chips in the bar and this block is left out.
 */
const Folded = (h: H, options: Options) =>
  h.div.class(cn("flex flex-col gap-0.5 sm:hidden")).children(
    options.auto !== null &&
      Row(h, {
        icon: Repeat,
        label: "Auto mode",
        message: ChatPageMessage.ClickedAuto(),
        on: options.auto,
      }),
    Row(h, {
      icon: Search,
      label: "Search in chat",
      message: ChatPageMessage.ClickedSearch(),
      on: options.searching,
    }),
    Row(h, {
      icon: ScrollText,
      label: "Prompt",
      message: ChatPageMessage.ClickedInspect(),
      on: options.inspecting,
    }),
    Row(h, {
      icon: NotebookPen,
      label: "Author's note",
      message: ChatPageMessage.ClickedNote(),
      on: options.noting,
    }),
    Row(h, {
      icon: BookOpenText,
      label: "Summary",
      message: ChatPageMessage.ClickedSummary(),
      on: options.summarizing,
    }),
    Row(h, {
      icon: Info,
      label: options.auto === null ? "About this character" : "About this group",
      message: ChatPageMessage.ClickedAbout(),
      on: options.about,
    }),
  );

const CurrentChat = (h: H, confirmingDelete: boolean) => [
  Row(h, { icon: Pencil, label: "Rename chat", message: ChatPageMessage.ClickedRenameChat() }),
  h.button
    .class(cn(item, confirmingDelete && "bg-destructive/15 text-destructive"))
    .attr("type", "button")
    .on("click", ChatPageMessage.ClickedDeleteChat())
    .children(
      Icon(
        h,
        Trash2,
        cn("size-4", confirmingDelete ? "text-destructive" : "text-muted-foreground"),
      ),
      confirmingDelete ? "Click again to delete" : "Delete chat",
    ),
];

/** The background and the exports, whose routes a group chat has no card for. */
const Files = (h: H, card: string, chat: string) => [
  h.div.class(cn("my-0.5 h-px bg-border")).children(),
  h.button
    .class(cn(item))
    .attr("type", "button")
    .on("click", ChatPageMessage.ClickedBackgrounds())
    .children(Icon(h, Wallpaper, "size-4 text-muted-foreground"), "Background…"),
  h.label
    .class(cn(item, "cursor-pointer"))
    .attr("role", "menuitem")
    .children(
      Icon(h, FileUp, "size-4 text-muted-foreground"),
      "Import chat…",
      h.input
        .class(cn("sr-only"))
        .attrs({ type: "file", accept: ".jsonl,.json,application/jsonl,application/json" })
        .value("")
        .on("change", ({ files }) => ChatPageMessage.ChoseChatImport({ files })),
    ),
  h.button
    .class(cn(item))
    .attrs({ type: "button", role: "menuitem" })
    .on("click", ChatPageMessage.ClickedBackups())
    .children(Icon(h, History, "size-4 text-muted-foreground"), "Restore backup…"),
  Download(h, card, chat, "txt", FileText, "Export as text"),
  Download(h, card, chat, "jsonl", FileJson, "Export as JSON Lines"),
];

/** The open chat, and what each of its actions shows as. */
type Options = {
  /** The card the background and the export routes take, or nothing in a group's chat. */
  readonly card: string | undefined;
  readonly chat: string | undefined;
  readonly open: boolean;
  readonly searching: boolean;
  readonly inspecting: boolean;
  readonly noting: boolean;
  readonly summarizing: boolean;
  readonly about: boolean;
  readonly confirmingDelete: boolean;
  /** Whether a group's auto mode runs, or null in a character's chat, which has none. */
  readonly auto: boolean | null;
  readonly look: MessageLook;
};

/**
 * What the chat's menu offers: at a phone's width the actions the header
 * folded in, and at every width the background this chat is shown on and the
 * chat as a file to keep.
 */
export const ChatMenu = (h: H, options: Options) => {
  const { card, chat } = options;
  if (!options.open || chat === undefined) return undefined;
  return h.div.children(
    h.div.class(cn("fixed inset-0 z-10")).on("click", ChatPageMessage.ClosedMenu()).children(),
    h.div
      .class(
        cn(
          "absolute top-14 right-2 z-20 flex w-60 flex-col gap-0.5 rounded-xl border border-border bg-popover p-1.5 shadow-xl backdrop-blur-xl sm:top-13 sm:right-5 sm:w-56",
        ),
      )
      .attr("role", "menu")
      .children(
        Folded(h, options),
        h.div.class(cn("my-0.5 h-px bg-border sm:hidden")).children(),
        ...CurrentChat(h, options.confirmingDelete),
        h.div.class(cn("my-0.5 h-px bg-border")).children(),
        ProfileSwitcher(h, { key: "profile-switcher" }),
        h.div.class(cn("my-0.5 h-px bg-border")).children(),
        Row(h, {
          icon: Palette,
          label: options.look === "written" ? "Templates: as written" : "Templates: theme",
          message: ChatPageMessage.ClickedToggleLook({
            look: options.look === "written" ? "theme" : "written",
          }),
          on: options.look === "written",
        }),
        ...(card === undefined ? [] : Files(h, card, chat)),
      ),
  );
};
