import type { Html } from "@effect/ui/html";
import { cn } from "../../components/ui/cn.ts";

/** The look of a text box on the settings page. */
export const input = cn(
  "h-9 w-full rounded-md border border-border bg-input px-3 text-sm outline-none placeholder:text-muted-foreground focus:border-primary/50",
);

/** The look of the button that saves a section. */
export const saveButton = cn(
  "inline-flex h-9 shrink-0 items-center gap-2 rounded-md bg-primary whitespace-nowrap px-4 text-sm font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:opacity-40",
);

/** The look of a quiet button beside the save button. */
export const quietButton = cn(
  "inline-flex h-9 items-center gap-2 rounded-md px-3 text-sm text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:opacity-40",
);

/** One block of a settings tab: a title, a line on what it does, and its controls. */
export const Panel = <M>(h: Html.H<M>, title: string, description: string) =>
  h.section
    .class(cn("flex flex-col gap-4 rounded-xl border border-border bg-glass-strong p-4 sm:p-5"))
    .children(
      h.header.children(
        h.h2.class(cn("font-semibold")).children(title),
        h.p.class(cn("mt-0.5 text-sm text-muted-foreground")).children(description),
      ),
    );

/** A short line under a control: an error in red, anything else muted. */
export const Note = <M>(h: Html.H<M>, text: string, tone: "error" | "quiet" = "quiet") =>
  text !== "" &&
  h.p
    .class(cn("text-sm", tone === "error" ? "text-destructive" : "text-muted-foreground"))
    .attr("role", tone === "error" ? "alert" : "status")
    .children(text);
