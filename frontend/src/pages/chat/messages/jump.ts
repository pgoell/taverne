import { Component, Mount } from "@effect/ui";
import { Effect, Schema, Stream } from "effect";

/** The attribute a message carries its index in, for `ScrollToMessage` to find it by. */
export const messageAttribute = "data-message";

/** The class that marks the message jumped to; `theme.css` plays it once. */
const found = "message-found";

/**
 * Brings message `at` into the middle of the scroller and marks it, in place
 * of opening the chat at its end. The messages arrive after the element, so
 * every change of `size` is another go at finding it, until it is there.
 */
export const ScrollToMessage = Mount.make(
  "ScrollToMessage",
  { args: { at: Schema.Number, size: Schema.Number } },
  (node: HTMLElement, args, changes) => {
    let shown: number | undefined;
    let marked: Element | undefined;
    const show = ({ at }: { readonly at: number }) =>
      Effect.sync(() => {
        if (shown === at) return;
        const message = node.querySelector(`[${messageAttribute}="${at}"]`);
        if (message === null) return;
        shown = at;
        marked?.classList.remove(found);
        marked = message;
        message.classList.add(found);
        message.scrollIntoView({ block: "center" });
      });
    return show(args).pipe(
      Effect.andThen(Stream.runForEach(changes, show)),
      Effect.andThen(Effect.never),
      Effect.as(Component.noop),
    );
  },
);
