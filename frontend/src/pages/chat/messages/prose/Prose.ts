import { Component, Mount } from "@effect/ui";
import type { Html } from "@effect/ui/html";
import DOMPurify from "dompurify";
import { Effect, Schema, Stream } from "effect";
import type { StateCore, Token } from "markdown-it";
import MarkdownIt from "markdown-it";
import { cn } from "../../../../components/ui/cn.ts";
import { keepMadeUpTags } from "./tags.ts";

const quotes = /("|“|”)/;

const html = (state: StateCore, content: string) => {
  const token = new state.Token("html_inline", "", 0);
  token.content = content;
  return token;
};

const markLine = (state: StateCore, children: ReadonlyArray<Token>) => {
  let open = false;
  const marked = children.flatMap((child) => {
    if (child.type !== "text") return [child];
    return child.content
      .split(quotes)
      .filter((part) => part !== "")
      .flatMap((part) => {
        const text = new state.Token("text", "", 0);
        text.content = part;
        if (!quotes.test(part)) return [text];
        open = !open;
        return open ? [html(state, "<q>"), text] : [text, html(state, "</q>")];
      });
  });
  return open ? [...marked, html(state, "</q>")] : marked;
};

const markDialogue = (state: StateCore) => {
  for (const block of state.tokens) {
    if (block.type === "inline" && block.children !== null) {
      block.children = markLine(state, block.children);
    }
  }
};

const markdown = new MarkdownIt({ html: true, linkify: true, breaks: true });
markdown.core.ruler.push("dialogue", (state) => {
  markDialogue(state);
});

/**
 * markdown-it reads a tag name as letters, digits and `-` only, as CommonMark
 * says (https://spec.commonmark.org/0.31.2/#tag-name), so it would show
 * `<internal_states>` as text where SillyTavern's showdown keeps it as HTML.
 */
const underscore = "-u005f-";
const spellTags = (text: string) =>
  text.replace(/<(\/?)([A-Za-z][\w-]*)/g, (tag, slash: string, name: string) =>
    name.includes("_") ? `<${slash}${name.replaceAll("_", underscore)}` : tag,
  );
const respellTags = (html: string) => html.replaceAll(underscore, "_");

const purify = DOMPurify(globalThis.window);
keepMadeUpTags(purify);

/**
 * A message's Markdown and HTML as safe HTML, as SillyTavern shows it:
 * scripts, handlers and comments go, `<details>`, `<font>` and made-up tags
 * stay, and `"speech"` is wrapped in `<q>` so the theme can colour it.
 */
export const toHtml = (text: string): string =>
  purify.sanitize(respellTags(markdown.render(spellTags(text))), {
    ALLOWED_ATTR: ["href", "title", "class", "color", "open"],
    FORBID_TAGS: ["style", "img", "video", "audio", "source", "picture"],
  });

const RenderProse = Mount.make(
  "RenderProse",
  { args: { html: Schema.String } },
  (node: HTMLElement, args, changes) =>
    Effect.sync(() => {
      node.innerHTML = args.html;
    }).pipe(
      Effect.andThen(
        Stream.runForEach(changes, ({ html }) =>
          Effect.sync(() => {
            node.innerHTML = html;
          }),
        ),
      ),
      Effect.andThen(Effect.never),
      Effect.as(Component.noop),
    ),
);

/** A block of roleplay prose from Markdown. */
export const Prose = <M>(h: Html.H<M>, text: string, className?: string) =>
  h.div.class(cn("prose-chat", className)).onMount(RenderProse({ html: toHtml(text) }));
