import type { Html } from "@effect/ui/html";
import { Undo2 } from "lucide";
import { cn } from "../../components/ui/cn.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { ChatPageMessage } from "./actions.ts";

/** The note that a message is about to be deleted, with the button that keeps it. */
export const UndoBar = (h: Html.H<ChatPageMessage>) =>
  h.div
    .class(
      cn(
        "absolute bottom-24 left-1/2 z-10 flex -translate-x-1/2 items-center gap-3 rounded-full border border-border bg-popover py-1.5 pr-1.5 pl-4 text-sm shadow-lg backdrop-blur",
      ),
    )
    .attr("role", "status")
    .children(
      "Message deleted",
      h.button
        .class(
          cn(
            "inline-flex items-center gap-1.5 rounded-full bg-accent px-3 py-1 font-medium transition-colors hover:bg-primary hover:text-primary-foreground",
          ),
        )
        .attr("type", "button")
        .on("click", ChatPageMessage.ClickedUndo())
        .children(Icon(h, Undo2, "size-3.5"), "Undo"),
    );
