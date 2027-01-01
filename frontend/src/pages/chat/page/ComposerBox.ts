import { Component, Mount } from "@effect/ui";
import { Effect, Schema, Stream } from "effect";

/**
 * Whether the browser sizes a text box to its text by itself
 * (https://drafts.csswg.org/css-ui-4/#field-sizing). Samsung Internet and
 * Firefox before it shipped do not, and keep a box at its `rows`.
 */
const sizesItself = () => typeof CSS !== "undefined" && CSS.supports("field-sizing", "content");

/**
 * SillyTavern's "Send on Enter: Auto": a phone or tablet keyboard's Enter
 * starts a new line and only the Send button sends.
 */
export const touchFirst = () =>
  globalThis.matchMedia?.("(hover: none) and (pointer: coarse)").matches ?? false;

const fitToText = (node: HTMLTextAreaElement, draft: string) =>
  requestAnimationFrame(() => {
    if (draft === "") {
      node.style.height = "";
      return;
    }
    node.style.height = "auto";
    node.style.height = `${node.scrollHeight}px`;
  });

/**
 * Tends the composer's box: grows it with the draft where the browser does
 * not, up to the height the CSS caps it at, and puts the caret where a
 * completion left off, so that typing goes on from there and the keyboard of
 * a phone stays up. `step` counts the completions taken, which is what tells
 * two takes to the same place apart.
 */
export const ComposerBox = Mount.make(
  "ComposerBox",
  { args: { at: Schema.Number, step: Schema.Number, draft: Schema.String } },
  (node: HTMLTextAreaElement, args, changes) => {
    const fits = !sizesItself();
    let step = args.step;
    if (fits && args.draft !== "") fitToText(node, args.draft);
    return changes.pipe(
      Stream.runForEach((next) =>
        Effect.sync(() => {
          if (fits) fitToText(node, next.draft);
          if (next.step === step) return;
          step = next.step;
          node.focus();
          node.setSelectionRange(next.at, next.at);
        }),
      ),
      Effect.andThen(Effect.never),
      Effect.as(Component.noop),
    );
  },
);
