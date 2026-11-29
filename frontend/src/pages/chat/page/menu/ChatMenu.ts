import type { Html } from "@effect/ui/html";
import { EllipsisVertical, FileJson, FileText, type IconNode, Wallpaper } from "lucide";
import { cn } from "../../../../components/ui/cn.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import { ChatPageMessage } from "../../actions.ts";
import { exportUrl, type Form } from "./background.ts";

type H = Html.H<ChatPageMessage>;

const item = cn(
  "flex h-10 w-full items-center gap-2.5 rounded-md px-2.5 text-left text-sm text-foreground transition-colors hover:bg-accent",
);

/** The button in the chat's header that opens the menu. */
export const ChatMenuButton = (h: H, open: boolean) =>
  h.button
    .class(
      cn(
        "flex size-8 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
        open && "bg-accent text-foreground",
      ),
    )
    .attrs({
      type: "button",
      "aria-label": "Chat menu",
      "aria-expanded": open ? "true" : "false",
      title: "Background and export",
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

/**
 * What the chat's menu offers: the background this chat is shown on, and the
 * chat as a file to keep. The export links carry the server's own file name,
 * which it sends as an attachment, so following one downloads and leaves the
 * page where it is.
 */
export const ChatMenu = (
  h: H,
  options: {
    readonly card: string;
    readonly chat: string | undefined;
    readonly open: boolean;
  },
) => {
  const chat = options.chat;
  if (!options.open || chat === undefined) return undefined;
  return h.div.children(
    h.div.class(cn("fixed inset-0 z-10")).on("click", ChatPageMessage.ClosedMenu()).children(),
    h.div
      .class(
        cn(
          "absolute top-13 right-2 z-20 flex w-56 flex-col gap-0.5 rounded-xl border border-border bg-popover p-1.5 shadow-xl backdrop-blur-xl sm:right-5",
        ),
      )
      .attr("role", "menu")
      .children(
        h.button
          .class(cn(item))
          .attr("type", "button")
          .on("click", ChatPageMessage.ClickedBackgrounds())
          .children(Icon(h, Wallpaper, "size-4 text-muted-foreground"), "Background…"),
        h.div.class(cn("my-0.5 h-px bg-border")).children(),
        Download(h, options.card, chat, "txt", FileText, "Export as text"),
        Download(h, options.card, chat, "jsonl", FileJson, "Export as JSON Lines"),
      ),
  );
};
