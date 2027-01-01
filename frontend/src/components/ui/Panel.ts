import { type Html, HtmlSubscription } from "@effect/ui/html";
import { cn } from "../../components/ui/cn.ts";

/** Closes a panel or dialog on Escape when enabled and focus is not inside an editable control. */
export const closeOnEscape = <M>(enabled: boolean, message: M) =>
  enabled
    ? [
        HtmlSubscription.onDocument(
          "keydown",
          ({ key, editable, defaultPrevented }) =>
            key === "Escape" && !editable && !defaultPrevented ? message : undefined,
          { preventDefault: true },
        ),
      ]
    : [];

/** The look of a text box on the settings page. */
export const input = cn(
  "h-10 w-full rounded-md border border-border bg-input px-3 text-sm outline-none placeholder:text-muted-foreground focus:border-primary/50 max-sm:text-base",
);

/** The look of the button that saves a section. */
export const saveButton = cn(
  "inline-flex h-10 shrink-0 items-center justify-center gap-2 rounded-md bg-primary whitespace-nowrap px-4 text-sm font-semibold text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-40",
);

/** The look of a quiet button beside the save button. */
export const quietButton = cn(
  "inline-flex h-10 shrink-0 items-center gap-2 rounded-md px-3 text-sm whitespace-nowrap text-muted-foreground transition-colors hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-40",
);

/** The look of a small button that shows an icon alone, as in a message's toolbar. */
export const iconButton = cn(
  "flex size-9 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-40 sm:size-8",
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

/** A setting that is on or off, as a switch with the label beside it. */
export const Switch = <M>(h: Html.H<M>, on: boolean, label: string, message: M) =>
  h.button
    .class(
      cn(
        "relative h-6 w-10 shrink-0 cursor-pointer rounded-full border border-border bg-input transition-colors focus-visible:ring-2 focus-visible:ring-ring after:absolute after:-inset-2",
        on && "border-primary/60 bg-primary/70",
      ),
    )
    .attrs({
      type: "button",
      role: "switch",
      "aria-checked": on ? "true" : "false",
      "aria-label": label,
    })
    .on("click", message)
    .children(
      h.span.class(
        cn(
          "absolute top-0.5 left-0.5 size-4.5 rounded-full bg-foreground/80 transition-transform",
          on && "translate-x-4 bg-primary-foreground",
        ),
      ),
    );

/** A short line under a control: an error in red, anything else muted. */
export const Note = <M>(h: Html.H<M>, text: string, tone: "error" | "quiet" = "quiet") =>
  text !== "" &&
  h.p
    .class(cn("text-sm", tone === "error" ? "text-destructive" : "text-muted-foreground"))
    .attr("role", tone === "error" ? "alert" : "status")
    .children(text);
