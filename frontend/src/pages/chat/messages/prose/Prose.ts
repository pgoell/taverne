import { Component, Mount } from "@effect/ui";
import type { Html } from "@effect/ui/html";
import DOMPurify from "dompurify";
import { Effect, Schema, Stream } from "effect";
import type { StateCore, Token } from "markdown-it";
import MarkdownIt from "markdown-it";
import { cn } from "../../../../components/ui/cn.ts";
import type { MediaPolicy } from "../../../../queries/settings/media/ReadExternalMedia.ts";
import { keepBlocksWhole } from "./blocks.ts";
import { hold } from "./media.ts";
import { tidyStyles } from "./styles/tidy.ts";
import { colourMadeUpTags, keepMadeUpTags } from "./tags/tags.ts";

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
 * `text` as the HTML Markdown makes of it, on one line, so it can stand inside
 * an HTML block of a message without a blank line ending that block.
 */
export const markdownLine = (text: string) => markdown.render(text).replaceAll("\n", "");

/**
 * markdown-it reads a tag name as letters, digits and `-` only, as CommonMark
 * says (https://spec.commonmark.org/0.31.2/#tag-name), so it would show
 * `<internal_states>` or `<orange:shout>` as text where SillyTavern's showdown
 * keeps it as HTML. A name must end at a space, `/` or `>`, so an autolink such
 * as `<https://…>` or `<mailto:…>` is not read as a tag. An opening tag is
 * respelled before its closer arrives, so a streaming reply stays coloured.
 */
const respellings = [
  ["_", "-u005f-"],
  [":", "-u003a-"],
] as const;
const tagName = /<(\/?)([A-Za-z][\w-]*(?::[A-Za-z][\w-]*)?)(?=[\s/>])/g;
const spellTags = (text: string) =>
  text.replace(tagName, (_tag, slash: string, name: string) =>
    respellings.reduce((spelt, [from, to]) => spelt.replaceAll(from, to), `<${slash}${name}`),
  );
const respellTags = (html: string) =>
  respellings.reduce((spelt, [from, to]) => spelt.replaceAll(to, from), html);

/**
 * What a message may hold: the tags Markdown makes, the ones a preset writes
 * by hand to draw a status panel, a phone or a call screen, and the media
 * SillyTavern renders in a message. `object`, `embed`, `iframe`, `svg`, `form`
 * and `script` are not among them, so neither a plugin surface nor a script
 * can be written into a reply. A `<style>` stays, scoped by [`tidyStyles`]. A
 * tag no one has heard of is kept by [`keepMadeUpTags`] instead, which cannot
 * reach a known tag this list leaves out.
 */
const tags = [
  "a",
  "abbr",
  "address",
  "article",
  "aside",
  "b",
  "big",
  "blockquote",
  "br",
  "button",
  "caption",
  "center",
  "cite",
  "code",
  "col",
  "colgroup",
  "dd",
  "del",
  "details",
  "div",
  "dl",
  "dt",
  "em",
  "figcaption",
  "figure",
  "font",
  "footer",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "header",
  "hr",
  "i",
  "input",
  "ins",
  "kbd",
  "label",
  "li",
  "main",
  "mark",
  "meter",
  "nav",
  "ol",
  "p",
  "pre",
  "progress",
  "q",
  "s",
  "section",
  "small",
  "span",
  "strong",
  "style",
  "sub",
  "summary",
  "sup",
  "table",
  "tbody",
  "td",
  "tfoot",
  "th",
  "thead",
  "time",
  "tr",
  "u",
  "ul",
  "wbr",
  "audio",
  "img",
  "source",
  "video",
];

/**
 * The attributes that survive. `srcset` and `poster` are left out rather than
 * weighed, because each one is a second way to name a URL; a URL in `style` is
 * weighed by [`tidyStyles`] like any other media.
 */
const attributes = [
  "align",
  "alt",
  "checked",
  "class",
  "color",
  "colspan",
  "controls",
  "datetime",
  "dir",
  "disabled",
  "face",
  "height",
  "high",
  "href",
  "loop",
  "low",
  "max",
  "min",
  "muted",
  "name",
  "open",
  "optimum",
  "placeholder",
  "readonly",
  "rowspan",
  "size",
  "src",
  "style",
  "title",
  "type",
  "value",
  "width",
];

const purify = DOMPurify(globalThis.window);
keepMadeUpTags(purify);

/** A message's Markdown, ready to put in the document. */
export interface Rendered {
  readonly html: string;
  /** Whether anything in it was kept from loading. */
  readonly blocked: boolean;
}

/**
 * A message's Markdown and HTML as safe HTML, as SillyTavern shows it:
 * scripts, handlers and comments go, `<details>`, `<font>` and made-up tags
 * stay, `"speech"` is wrapped in `<q>` so the theme can colour it, styles
 * stay inside the message, and its pictures, sound and video are kept out when
 * `policy` blocks them, each with a note left where it was.
 */
export const render = (text: string, policy: MediaPolicy): Rendered => {
  const key = `${policy}:${text}`;
  const known = rendered.get(key);
  if (known !== undefined) {
    rendered.delete(key);
    rendered.set(key, known);
    return known;
  }
  const fresh = renderAnew(text, policy);
  rendered.set(key, fresh);
  if (rendered.size > KEPT) rendered.delete(rendered.keys().next().value ?? key);
  return fresh;
};

/**
 * How many rendered messages [`render`] keeps: a full page of the chat with
 * room for each message's reasoning, its swipes and a reply streaming in.
 */
const KEPT = 1000;

/**
 * Every view of the chat draws each message again, a key typed in the composer
 * among them, and Markdown with DOMPurify is the bulk of that cost. Map keeps
 * insertion order, so the first key is the one used longest ago.
 */
const rendered = new Map<string, Rendered>();

const renderAnew = (text: string, policy: MediaPolicy): Rendered => {
  const fragment = purify.sanitize(respellTags(markdown.render(spellTags(keepBlocksWhole(text)))), {
    ALLOWED_TAGS: tags,
    ALLOWED_ATTR: attributes,
    ADD_DATA_URI_TAGS: ["img"],
    RETURN_DOM_FRAGMENT: true,
    FORCE_BODY: true,
  });
  const blocked = [hold(fragment, policy), tidyStyles(fragment, policy)].includes(true);
  colourMadeUpTags(fragment);
  const held = window.document.createElement("div");
  held.append(fragment);
  return { html: held.innerHTML, blocked };
};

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
export const Prose = <M>(h: Html.H<M>, rendered: Rendered, className?: string) =>
  h.div.class(cn("prose-chat", className)).onMount(RenderProse({ html: rendered.html }));
