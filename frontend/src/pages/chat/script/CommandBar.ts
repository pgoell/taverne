import type { Html } from "@effect/ui/html";
import { cn } from "../../../components/ui/cn.ts";
import type { Offer } from "./Completion.ts";

/**
 * What the command input offers, above the composer so that a phone's
 * keyboard does not cover it, and with rows a thumb can hit.
 */
export const CommandBar = <M>(
  h: Html.H<M>,
  offer: Offer,
  picked: number,
  pick: (index: number) => M,
) =>
  h.ul
    .class(
      cn(
        "mx-2 mb-1 max-h-[min(16rem,38dvh)] overflow-y-auto overscroll-contain rounded-xl border border-border bg-glass-strong p-1 shadow-lg backdrop-blur-xl backdrop-saturate-150 sm:mx-5 sm:max-h-64",
      ),
    )
    .attrs({ role: "listbox", "aria-label": "Commands" })
    .children(
      ...offer.options.map((option, index) =>
        h.li
          .attrs({ role: "option", "aria-selected": index === picked ? "true" : "false" })
          .children(
            h.button
              .class(
                cn(
                  "flex min-h-11 w-full items-center gap-3 rounded-lg px-3 text-left transition-colors hover:bg-accent",
                  index === picked && "bg-accent",
                ),
              )
              .attr("type", "button")
              .on("click", pick(index))
              .children(
                h.span.class(cn("font-mono text-sm text-foreground")).children(option.label),
                option.hint !== "" &&
                  h.span
                    .class(cn("ml-auto truncate font-mono text-xs text-muted-foreground"))
                    .children(option.hint),
              ),
          ),
      ),
    );
