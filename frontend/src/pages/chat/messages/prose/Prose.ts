import { Component, Mount } from "@effect/ui";
import type { Html } from "@effect/ui/html";
import DOMPurify from "dompurify";
import { Effect, Schema, Stream } from "effect";
import type { StateCore, Token } from "markdown-it";
import MarkdownIt from "markdown-it";
import { cn } from "../../../../components/ui/cn.ts";
import type { MediaPolicy } from "../../../../queries/settings/ReadExternalMedia.ts";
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

/**
 * What a message may hold: the tags Markdown makes, the ones a preset writes
 * by hand, and the media SillyTavern renders in a message. `object`, `embed`,
 * `iframe`, `svg`, `form` and `script` are not among them, so neither a plugin
 * surface nor a script can be written into a reply. A tag no one has heard of
 * is kept by [`keepMadeUpTags`] instead, which cannot reach a known tag this
 * list leaves out.
 */
const tags = [
  "a",
  "b",
  "blockquote",
  "br",
  "code",
  "del",
  "details",
  "div",
  "em",
  "font",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "hr",
  "ins",
  "li",
  "ol",
  "p",
  "pre",
  "q",
  "s",
  "span",
  "strong",
  "sub",
  "summary",
  "sup",
  "table",
  "tbody",
  "td",
  "th",
  "thead",
  "tr",
  "ul",
  "audio",
  "img",
  "source",
  "video",
];

/**
 * The attributes that survive. `srcset`, `poster` and `style` are left out
 * rather than weighed, because each one is a second way to name a URL; the
 * `style` that colours a tag named after a colour is set after this list is
 * applied, and holds a colour name and nothing else.
 */
const attributes = [
  "alt",
  "class",
  "color",
  "controls",
  "height",
  "href",
  "loop",
  "muted",
  "open",
  "src",
  "title",
  "type",
  "width",
];

/** The tags whose `src` loads media, and the only tags that keep one. */
const media = "img, audio, video, source";

/** A player shows nothing of its own, so a note in its place stands for it. */
const players = new Set(["AUDIO", "VIDEO"]);

const inline = /^data:image[/]/i;

const parsed = (src: string): URL | undefined => {
  try {
    return new URL(src, window.location.href);
  } catch {
    return undefined;
  }
};

/**
 * Whether the browser may fetch `src` at all: a relative URL, `http`, `https`,
 * or a picture carried inline. `javascript:`, `data:text/html` and every other
 * scheme are refused whatever the policy says.
 */
const fetchable = (src: string): boolean => {
  if (inline.test(src)) return true;
  const url = parsed(src);
  return url !== undefined && (url.protocol === "http:" || url.protocol === "https:");
};

/**
 * Whether `src` names an origin other than the page's. A picture carried
 * inline names no origin and reaches out to none, so it counts as the page's
 * own, as SillyTavern's check also leaves it.
 *
 * The URL is parsed rather than matched, so `https://example.com@host/x`
 * cannot read as this origin.
 */
const external = (src: string): boolean => {
  if (inline.test(src)) return false;
  const url = parsed(src);
  return url === undefined || url.origin !== window.location.origin;
};

/** What becomes of one piece of media. */
type Verdict =
  /** It loads. */
  | "load"
  /** The policy keeps it out, and a note says so where it was. */
  | "hold"
  /** Nothing could load it, so it goes without a note: there is nothing to allow. */
  | "drop";

const verdict = (element: Element, policy: MediaPolicy): Verdict => {
  const src = element.getAttribute("src");
  if (src === null || src === "") {
    return players.has(element.tagName) ? "load" : "drop";
  }
  if (!fetchable(src)) return "drop";
  return policy === "allowed" || !external(src) ? "load" : "hold";
};

/**
 * The element a note takes the place of. A `<source>` is no use without the
 * player around it, and a note left inside a player would never be shown,
 * because a player draws its children only where it cannot play at all.
 */
const shown = (element: Element): Element => {
  const parent = element.parentElement;
  return element.tagName === "SOURCE" && parent !== null && players.has(parent.tagName)
    ? parent
    : element;
};

/**
 * The note's own class. A message cannot write it: [`keepMadeUpTags`] renames
 * every class an author writes to `custom-<name>`, and the note is made here,
 * after that pass, so no message can claim media was held back when none was.
 */
const BLOCKED = "media-blocked";

const note = () => {
  const span = window.document.createElement("span");
  span.className = BLOCKED;
  span.textContent = "External media blocked";
  return span;
};

/**
 * Puts a note where each piece of media the policy keeps out was, so that a
 * reader sees it was held back rather than that the message was short. A `src`
 * on any other tag goes, because the attribute list cannot name a tag.
 */
const hold = (fragment: DocumentFragment, policy: MediaPolicy): boolean => {
  const held = new Set<Element>();
  for (const element of fragment.querySelectorAll("[src]")) {
    if (!element.matches(media)) element.removeAttribute("src");
  }
  for (const element of fragment.querySelectorAll(media)) {
    switch (verdict(element, policy)) {
      case "hold":
        held.add(shown(element));
        break;
      case "drop":
        element.remove();
        break;
      case "load":
        break;
    }
  }
  for (const element of held) element.replaceWith(note());
  return held.size > 0;
};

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
 * stay, `"speech"` is wrapped in `<q>` so the theme can colour it, and its
 * pictures, sound and video are kept out when `policy` blocks them, each with
 * a note left where it was.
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
  const fragment = purify.sanitize(respellTags(markdown.render(spellTags(text))), {
    ALLOWED_TAGS: tags,
    ALLOWED_ATTR: attributes,
    ADD_DATA_URI_TAGS: ["img"],
    RETURN_DOM_FRAGMENT: true,
  });
  const blocked = hold(fragment, policy);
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
