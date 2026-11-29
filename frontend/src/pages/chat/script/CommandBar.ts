import { Component, Mount } from "@effect/ui";
import type { Html } from "@effect/ui/html";
import { Effect, Schema, Stream } from "effect";
import { cn } from "../../../components/ui/cn.ts";
import type { Offer } from "./Completion.ts";

/**
 * Puts the caret where a completion left off, so that typing goes on from
 * there and the keyboard of a phone stays up. `step` counts the completions
 * taken, which is what tells two takes to the same place apart.
 */
export const PlaceCaret = Mount.make(
  "PlaceCaret",
  { args: { at: Schema.Number, step: Schema.Number } },
  (node: HTMLTextAreaElement, _args, changes) =>
    changes.pipe(
      Stream.changesWith((left, right) => left.step === right.step),
      Stream.drop(1),
      Stream.runForEach(({ at }) =>
        Effect.sync(() => {
          node.focus();
          node.setSelectionRange(at, at);
        }),
      ),
      Effect.andThen(Effect.never),
      Effect.as(Component.noop),
    ),
);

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
        "mx-2 mb-1 max-h-64 overflow-y-auto rounded-xl border border-border bg-glass-strong p-1 shadow-lg backdrop-blur-xl backdrop-saturate-150 sm:mx-5",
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
