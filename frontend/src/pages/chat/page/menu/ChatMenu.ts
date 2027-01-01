import type { Html } from "@effect/ui/html";
import {
  BookOpenText,
  Brain,
  DollarSign,
  EllipsisVertical,
  FileJson,
  FileText,
  FileUp,
  History,
  type IconNode,
  Info,
  Layers,
  NotebookPen,
  Palette,
  Pencil,
  Plus,
  Repeat,
  ScrollText,
  Trash2,
  Wallpaper,
  X,
} from "lucide";
import { cn } from "../../../../components/ui/cn.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import type { MessageLook } from "../../../../queries/settings/media/ReadMessageLook.ts";
import { ChatPageMessage } from "../../actions.ts";
import { exportUrl, type Form } from "./background.ts";
import { ProfileSwitcher } from "./ProfileSwitcher.ts";

type H = Html.H<ChatPageMessage>;

const item = cn(
  "flex h-11 w-full items-center gap-2.5 rounded-md px-2.5 text-left text-sm text-foreground transition-colors hover:bg-accent sm:h-9",
);

/** The button in the chat's header that opens the menu. */
export const ChatMenuButton = (h: H, open: boolean) =>
  h.button
    .class(
      cn(
        "flex size-9 shrink-0 items-center justify-center rounded-full text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-8 sm:rounded-md",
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
    readonly state?: string | undefined;
  },
) =>
  h.button
    .class(cn(item, options.on === true && options.state === undefined && "bg-accent"))
    .attrs({
      type: "button",
      role: "menuitem",
      ...(options.on === undefined ? {} : { "aria-pressed": options.on ? "true" : "false" }),
    })
    .on("click", options.message)
    .children(
      Icon(h, options.icon, "size-4 shrink-0 text-muted-foreground"),
      h.span.class(cn("min-w-0 flex-1 truncate")).children(options.label),
      options.state !== undefined &&
        h.span
          .class(
            cn(
              "shrink-0 rounded-full px-2 py-0.5 text-[11px]",
              options.on ? "bg-primary/15 text-primary" : "bg-muted text-muted-foreground",
            ),
          )
          .children(options.state),
    );

/**
 * The actions the header has no room for at a phone's width: there the bar
 * holds the portrait, the chat, search and this sheet, and from `sm` the same
 * actions are chips in the bar and this block is left out.
 */
const Folded = (h: H, options: Options) =>
  h.div.class(cn("flex flex-col gap-0.5 sm:hidden")).children(
    Row(h, {
      icon: Plus,
      label: "New chat",
      message: ChatPageMessage.ClickedNewChat(),
    }),
    options.auto !== null &&
      Row(h, {
        icon: Repeat,
        label: "Auto mode",
        message: ChatPageMessage.ClickedAuto(),
        on: options.auto,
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
    .attrs({ type: "button", role: "menuitem" })
    .on("click", ChatPageMessage.ClickedDeleteChat())
    .children(
      Icon(
        h,
        Trash2,
        cn("size-4", confirmingDelete ? "text-destructive" : "text-muted-foreground"),
      ),
      confirmingDelete ? "Confirm delete" : "Delete chat",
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
  readonly inspecting: boolean;
  readonly noting: boolean;
  readonly summarizing: boolean;
  readonly about: boolean;
  readonly confirmingDelete: boolean;
  /** Whether a group's auto mode runs, or null in a character's chat, which has none. */
  readonly auto: boolean | null;
  readonly look: MessageLook;
  readonly showThinking: boolean;
  readonly showInternalStates: boolean;
  readonly showCost: boolean;
};

/**
 * What the chat's menu offers: on phones a thumb-reachable bottom sheet with
 * the header's folded actions, display toggles and file actions; on wider
 * screens a compact dropdown under the header button.
 */
export const ChatMenu = (h: H, options: Options) => {
  const { card, chat } = options;
  if (!options.open || chat === undefined) return undefined;
  return h.div.children(
    h.div
      .class(cn("fixed inset-0 z-20 bg-black/45 sm:z-10 sm:bg-transparent"))
      .on("click", ChatPageMessage.ClosedMenu())
      .children(),
    h.div
      .class(
        cn(
          "fixed inset-x-0 bottom-0 z-30 flex max-h-[82dvh] flex-col gap-0.5 overflow-y-auto rounded-t-2xl border-t border-border bg-popover px-3 pt-2 pb-[max(1rem,env(safe-area-inset-bottom))] shadow-2xl backdrop-blur-xl sm:absolute sm:inset-x-auto sm:top-13 sm:right-5 sm:bottom-auto sm:z-20 sm:max-h-[calc(100%-4rem)] sm:w-60 sm:overflow-y-auto sm:rounded-xl sm:border sm:p-1.5 sm:shadow-xl",
        ),
      )
      .attr("role", "menu")
      .children(
        h.div
          .class(cn("mx-auto mb-1 h-1 w-9 shrink-0 rounded-full bg-border sm:hidden"))
          .attr("aria-hidden", "true"),
        h.div.class(cn("mb-1 flex items-center justify-between px-1 sm:hidden")).children(
          h.span.class(cn("font-serif text-base font-medium")).children("Chat options"),
          h.button
            .class(
              cn(
                "flex size-9 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
              ),
            )
            .attrs({ type: "button", "aria-label": "Close menu" })
            .on("click", ChatPageMessage.ClosedMenu())
            .children(Icon(h, X, "size-4")),
        ),
        Row(h, {
          icon: Brain,
          label: "Thinking",
          message: ChatPageMessage.ClickedToggleThinking({ show: !options.showThinking }),
          on: options.showThinking,
          state: options.showThinking ? "On" : "Off",
        }),
        Row(h, {
          icon: Layers,
          label: "Internal states",
          message: ChatPageMessage.ClickedToggleInternalStates({
            show: !options.showInternalStates,
          }),
          on: options.showInternalStates,
          state: options.showInternalStates ? "On" : "Off",
        }),
        Row(h, {
          icon: DollarSign,
          label: "Costs",
          message: ChatPageMessage.ClickedToggleCost({ show: !options.showCost }),
          on: options.showCost,
          state: options.showCost ? "On" : "Off",
        }),
        Row(h, {
          icon: Palette,
          label: "Templates",
          message: ChatPageMessage.ClickedToggleLook({
            look: options.look === "written" ? "theme" : "written",
          }),
          on: options.look === "written",
          state: options.look === "written" ? "Written" : "Theme",
        }),
        h.div.class(cn("my-0.5 h-px bg-border")).children(),
        Folded(h, options),
        h.div.class(cn("my-0.5 h-px bg-border sm:hidden")).children(),
        ...CurrentChat(h, options.confirmingDelete),
        h.div.class(cn("my-0.5 h-px bg-border")).children(),
        ProfileSwitcher(h, { key: "profile-switcher" }),
        ...(card === undefined ? [] : Files(h, card, chat)),
      ),
  );
};
