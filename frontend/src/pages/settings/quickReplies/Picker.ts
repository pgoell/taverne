import type { Html } from "@effect/ui/html";
import { ChevronDown, ChevronUp, Plus, X } from "lucide";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { input } from "../../../components/ui/Panel.ts";
import { type Listed, unpickedOf } from "./sets.ts";

/** What a set list's controls report, each the consumer's own message. */
export interface Picks<M> {
  readonly add: (set: string) => M;
  readonly remove: (at: number) => M;
  readonly move: (at: number, by: -1 | 1) => M;
  readonly shown: (at: number, visible: boolean) => M;
}

const iconButton = cn(
  "flex size-9 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:opacity-30",
);

const Row = <M>(
  h: Html.H<M>,
  set: string,
  at: number,
  last: boolean,
  visible: boolean,
  picks: Picks<M>,
) =>
  h.li
    .class(cn("flex items-center gap-1 rounded-md border border-border bg-black/15 py-1 pr-1 pl-2"))
    .children(
      h.span.class(cn("min-w-0 flex-1 truncate text-sm")).children(set),
      h.label
        .class(
          cn(
            "flex h-9 shrink-0 cursor-pointer items-center gap-1.5 rounded-md px-2 text-xs text-muted-foreground",
          ),
        )
        .attr("title", "Show this set's buttons on the bar")
        .children(
          h.input
            .class(cn("size-4 accent-primary"))
            .attr("type", "checkbox")
            .checked(visible)
            .on("change", ({ checked }) => picks.shown(at, checked)),
          h.span.class(cn("hidden sm:inline")).children("Buttons"),
        ),
      h.button
        .class(iconButton)
        .attrs({ type: "button", "aria-label": `Move ${set} up` })
        .disabled(at === 0)
        .on("click", picks.move(at, -1))
        .children(Icon(h, ChevronUp, "size-4")),
      h.button
        .class(iconButton)
        .attrs({ type: "button", "aria-label": `Move ${set} down` })
        .disabled(last)
        .on("click", picks.move(at, 1))
        .children(Icon(h, ChevronDown, "size-4")),
      h.button
        .class(cn(iconButton, "hover:text-destructive"))
        .attrs({ type: "button", "aria-label": `Remove ${set}` })
        .on("click", picks.remove(at))
        .children(Icon(h, X, "size-4")),
    );

/**
 * One set list: the sets in the order their buttons are drawn, each with the
 * switch that keeps its buttons off the bar, and a control that adds a set the
 * list does not hold yet.
 */
export const SetPicker = <M>(
  h: Html.H<M>,
  options: {
    readonly list: Listed;
    readonly names: ReadonlyArray<string>;
    readonly empty: string;
    readonly picks: Picks<M>;
  },
) => {
  const spare = unpickedOf(options.list, options.names);
  return h.div.class(cn("flex flex-col gap-2")).children(
    options.list.length === 0
      ? h.p.class(cn("text-sm text-muted-foreground")).children(options.empty)
      : h.ul
          .class(cn("flex flex-col gap-1.5"))
          .children(
            ...options.list.map((shown, at) =>
              Row(
                h,
                shown.set,
                at,
                at === options.list.length - 1,
                shown.is_visible !== false,
                options.picks,
              ).key(shown.set),
            ),
          ),
    spare.length > 0 &&
      h.label.class(cn("flex items-center gap-2")).children(
        h.span
          .class(cn("flex size-9 shrink-0 items-center justify-center text-muted-foreground"))
          .children(Icon(h, Plus, "size-4")),
        h.select
          .class(cn(input, "flex-1"))
          .attr("aria-label", "Add a set")
          .value("")
          .on("change", ({ value }) => (value === "" ? undefined : options.picks.add(value)))
          .children(
            h.option.attr("value", "").children("Add a set…"),
            ...spare.map((name) => h.option.attr("value", name).children(name)),
          ),
      ),
  );
};
