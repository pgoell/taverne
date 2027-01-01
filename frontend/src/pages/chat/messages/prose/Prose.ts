import { Component, Mount } from "@effect/ui";
import type { Html } from "@effect/ui/html";
import DOMPurify from "dompurify";
import { Effect, Schema, Stream } from "effect";
import type { StateCore, Token } from "markdown-it";
import MarkdownIt from "markdown-it";
import { cn } from "../../../../components/ui/cn.ts";
import type { MediaPolicy } from "../../../../queries/settings/media/ReadExternalMedia.ts";
import { hold } from "./media.ts";
import { keepBlocksWhole, renderHtmlBlockMarkdown } from "./repair/blocks.ts";
import { repairProse } from "./repair/repair.ts";
import { formatInternalStateSection } from "./scripts/rows.ts";
import { tidyStyles } from "./styles/tidy.ts";
import { colourMadeUpTags, keepMadeUpTags } from "./tags/tags.ts";

const quotes = /("|“|”)/;

const html = (state: StateCore, content: string) => {
  const token = new state.Token("html_inline", "", 0);
  token.content = content;
  return token;
};

const structuralOpen =
  /^<(?:div|details|summary|table|tr|td|th|section|article|aside|header|footer|nav|ul|ol|li|pre|code|style|svg)\b/i;
const structuralClose =
  /^<\/(?:div|details|summary|table|tr|td|th|section|article|aside|header|footer|nav|ul|ol|li|pre|code|style|svg)\s*>/i;

const markQuotePart = (
  state: StateCore,
  part: string,
  afterDigit: boolean,
  open: { value: boolean },
): ReadonlyArray<Token> => {
  const text = new state.Token("text", "", 0);
  text.content = part;
  if (!quotes.test(part) || (!open.value && part === '"' && afterDigit)) return [text];
  if (part === "“") {
    const already = open.value;
    open.value = true;
    return already ? [html(state, "</q>"), html(state, "<q>"), text] : [html(state, "<q>"), text];
  }
  if (part === "”") {
    if (!open.value) return [text];
    open.value = false;
    return [text, html(state, "</q>")];
  }
  open.value = !open.value;
  return open.value ? [html(state, "<q>"), text] : [text, html(state, "</q>")];
};

const markLine = (state: StateCore, children: ReadonlyArray<Token>) => {
  const open = { value: false };
  let htmlDepth = 0;
  let prevChar = "";
  const marked = children.flatMap((child) => {
    if (child.type === "html_inline") {
      if (structuralOpen.test(child.content) && !child.content.endsWith("/>")) htmlDepth++;
      else if (structuralClose.test(child.content) && htmlDepth > 0) htmlDepth--;
      return [child];
    }
    if (child.type !== "text" || htmlDepth > 0) return [child];
    return child.content
      .split(quotes)
      .filter((part) => part !== "")
      .flatMap((part) => {
        const afterDigit = /\d$/.test(prevChar);
        prevChar = part.slice(-1);
        return markQuotePart(state, part, afterDigit, open);
      });
  });
  return open.value ? [...marked, html(state, "</q>")] : marked;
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

/** `text` as the HTML Markdown makes of one line of it, with no paragraph around it. */
export const markdownInline = (text: string) => markdown.renderInline(text);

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
 * by hand to draw a status panel, a phone or a call screen, safe vector icons
 * (`svg` geometry without scripts or foreign objects), and the media
 * SillyTavern renders in a message. `object`, `embed`, `iframe`, `form` and
 * `script` are not among them. A `<style>` stays, scoped by [`tidyStyles`].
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
  "svg",
  "g",
  "path",
  "circle",
  "ellipse",
  "rect",
  "line",
  "polyline",
  "polygon",
  "defs",
  "linearGradient",
  "radialGradient",
  "stop",
];

/**
 * The attributes that survive. `srcset` and `poster` are left out rather than
 * weighed, because each one is a second way to name a URL; `id`, `for` and
 * `<input name>` are namespaced per message by [`keepMadeUpTags`] so pure-CSS
 * tabs work without colliding with app ids or sibling messages.
 */
const attributes = [
  "align",
  "alt",
  "checked",
  "class",
  "clip-rule",
  "color",
  "colspan",
  "controls",
  "cx",
  "cy",
  "d",
  "datetime",
  "dir",
  "disabled",
  "face",
  "fill",
  "fill-rule",
  "for",
  "height",
  "high",
  "href",
  "id",
  "loop",
  "low",
  "max",
  "min",
  "muted",
  "name",
  "offset",
  "opacity",
  "open",
  "optimum",
  "placeholder",
  "points",
  "preserveAspectRatio",
  "r",
  "readonly",
  "rowspan",
  "rx",
  "ry",
  "size",
  "src",
  "stop-color",
  "stop-opacity",
  "stroke",
  "stroke-linecap",
  "stroke-linejoin",
  "stroke-width",
  "style",
  "title",
  "transform",
  "type",
  "value",
  "viewBox",
  "width",
  "x",
  "x1",
  "x2",
  "xmlns",
  "y",
  "y1",
  "y2",
];

let activeScope = "";
const purify = DOMPurify(globalThis.window);
keepMadeUpTags(purify, () => activeScope);

const MAX_CACHED_RENDERS = 1000;

/**
 * Keeps the last results made, by key: every view of the chat draws each
 * message again, a key typed in the composer among them. A Map keeps insertion
 * order, so the first key is the one used longest ago.
 */
export const remembering = <A>() => {
  const kept = new Map<string, A>();
  return (key: string, make: () => A): A => {
    const value = kept.get(key) ?? make();
    kept.delete(key);
    kept.set(key, value);
    if (kept.size > MAX_CACHED_RENDERS) kept.delete(kept.keys().next().value ?? key);
    return value;
  };
};

/**
 * Keeps only the last result made: a streaming reply's text changes on every
 * tick, so its throwaway prefixes stay out of the long-lived cache.
 */
export const rememberingLast = <A>() => {
  let last: { readonly key: string; readonly value: A } | undefined;
  return (key: string, make: () => A): A => {
    if (last?.key !== key) last = { key, value: make() };
    return last.value;
  };
};

const rendered = remembering<Rendered>();
const renderedStreaming = rememberingLast<Rendered>();

/** A message's Markdown, ready to put in the document. */
export interface Rendered {
  readonly html: string;
  /** Whether anything in it was kept from loading. */
  readonly blocked: boolean;
  /** Whether the message holds structured template widgets (HTML cards, tables, trackers or scene bars). */
  readonly rich: boolean;
  /** The per-message CSS scope attribute value, or empty when unscoped. */
  readonly scope: string;
}

/**
 * A message's Markdown and HTML as safe HTML, as SillyTavern shows it:
 * scripts, handlers and comments go, `<details>`, `<font>`, safe `<svg>` and
 * made-up tags stay, `"speech"` is wrapped in `<q>` so the theme can colour
 * it, styles stay inside that message, and its pictures, sound and video are
 * kept out when `policy` blocks them, each with a note left where it was.
 */
export const render = (
  text: string,
  policy: MediaPolicy,
  scope = "",
  streaming = false,
): Rendered => {
  const key = `${policy}:${scope}:${streaming ? "1" : "0"}:${text}`;
  return (streaming ? renderedStreaming : rendered)(key, () =>
    renderAnew(text, policy, scope, streaming),
  );
};

const sceneBarPattern = /^\[\s*([^\n[\]]+)\s*\]$/;
const unclosedSceneBarPattern = /^\[\s*([^\n[\]]+?)\s*\]?$/;

/**
 * Turns a leading bracketed status strip (`[ 🕰️ 2:14 PM | 📍 Apartment | ☀️ 28°C ]`)
 * into a clean flex chip bar separated from story prose. Once finished, tolerates
 * a missing trailing `]` when the strip holds pipe-separated fields.
 */
const promoteSceneBar = (fragment: DocumentFragment, streaming: boolean) => {
  const first = fragment.firstElementChild;
  if (first === null || first.tagName !== "P" || first.children.length > 0) return false;
  const raw = first.textContent?.trim() ?? "";
  if (raw.length > 260) return false;
  const pattern = streaming ? sceneBarPattern : unclosedSceneBarPattern;
  const inner = pattern.exec(raw)?.[1];
  if (inner === undefined) return false;
  const parts = inner
    .split(/\s*\|\s*/)
    .map((part) => part.trim())
    .filter((part) => part !== "");
  if (parts.length < 2) return false;
  const document = fragment.ownerDocument;
  const bar = document.createElement("div");
  bar.className = "prose-scene-bar";
  for (const part of parts) {
    const item = document.createElement("span");
    item.className = "prose-scene-item";
    item.textContent = part;
    bar.append(item);
  }
  first.replaceWith(bar);
  return true;
};

const wrapTables = (fragment: DocumentFragment) => {
  const document = fragment.ownerDocument;
  for (const table of fragment.querySelectorAll("table")) {
    if (table.parentElement?.classList.contains("prose-table")) continue;
    const wrapper = document.createElement("div");
    wrapper.className = "prose-table";
    table.before(wrapper);
    wrapper.append(table);
  }
};

const widthDecl = /(?:^|;)\s*width\s*:\s*([^;]+)/i;

const stripInternalStateStyle = (el: HTMLElement) => {
  const rawStyle = el.getAttribute("style") ?? "";
  el.removeAttribute("style");
  if (el.tagName !== "DIV") return;
  if (el.childNodes.length === 0) {
    const width = widthDecl.exec(rawStyle)?.[1]?.trim();
    if (width === undefined) return;
    el.classList.add("prose-meter-fill");
    el.setAttribute("style", `width: ${width}`);
    return;
  }
  if (el.querySelector(":scope > div:empty") !== null) {
    el.classList.add("prose-meter-track");
    el.parentElement?.classList.add("prose-meter-row");
  }
};

const prepareInternalStates = (fragment: DocumentFragment) => {
  for (const block of fragment.querySelectorAll("internal_states")) {
    block.classList.add("prose-internal-states");
    for (const details of block.querySelectorAll("details[open]")) {
      details.removeAttribute("open");
    }
    for (const el of block.querySelectorAll<HTMLElement>("[style]")) {
      stripInternalStateStyle(el);
    }
    for (const details of block.querySelectorAll<HTMLDetailsElement>("details")) {
      formatInternalStateSection(details);
    }
  }
};

const richSelector =
  "style, table, details, internal_states, svg, .prose-scene-bar, div[style], div[class], section[style], section[class]";

const renderAnew = (
  text: string,
  policy: MediaPolicy,
  scope: string,
  streaming: boolean,
): Rendered => {
  activeScope = scope;
  const prepared = keepBlocksWhole(repairProse(text, streaming));
  const fragment = purify.sanitize(respellTags(markdown.render(spellTags(prepared))), {
    ALLOWED_TAGS: tags,
    ALLOWED_ATTR: attributes,
    ADD_DATA_URI_TAGS: ["img"],
    RETURN_DOM_FRAGMENT: true,
    FORCE_BODY: true,
  });
  activeScope = "";
  if (fragment === null) {
    return { html: "", blocked: false, rich: false, scope };
  }
  const blocked = [hold(fragment, policy), tidyStyles(fragment, policy, scope)].includes(true);
  renderHtmlBlockMarkdown(fragment);
  colourMadeUpTags(fragment);
  prepareInternalStates(fragment);
  promoteSceneBar(fragment, streaming);
  wrapTables(fragment);
  const rich = fragment.querySelector(richSelector) !== null;
  const held = window.document.createElement("div");
  held.append(fragment);
  return { html: held.innerHTML, blocked, rich, scope };
};

const detailsKey = (element: HTMLDetailsElement, counts: Map<string, number>) => {
  const label = (element.querySelector(":scope > summary")?.textContent ?? "")
    .replace(/\s+/g, " ")
    .replace(/\s+\d+(?:\s+updating…)?$/, "")
    .trim();
  const seen = counts.get(label) ?? 0;
  counts.set(label, seen + 1);
  return `${label}#${seen}`;
};

const snapshotInteractive = (node: HTMLElement) => {
  const openDetails = new Map<string, boolean>();
  const counts = new Map<string, number>();
  for (const details of node.querySelectorAll("details")) {
    openDetails.set(detailsKey(details, counts), details.open);
  }
  const checkedInputs = new Map<string, boolean>();
  for (const input of node.querySelectorAll<HTMLInputElement>(
    'input[id][type="radio"], input[id][type="checkbox"]',
  )) {
    checkedInputs.set(input.id, input.checked);
  }
  return { openDetails, checkedInputs };
};

const applyHtmlPreservingState = (node: HTMLElement, html: string) => {
  const hadContent = node.childNodes.length > 0;
  const snapshot = hadContent ? snapshotInteractive(node) : undefined;
  node.innerHTML = html;
  if (snapshot === undefined) return;
  const counts = new Map<string, number>();
  for (const details of node.querySelectorAll("details")) {
    const wasOpen = snapshot.openDetails.get(detailsKey(details, counts));
    if (wasOpen !== undefined) details.open = wasOpen;
  }
  for (const input of node.querySelectorAll<HTMLInputElement>(
    'input[id][type="radio"], input[id][type="checkbox"]',
  )) {
    const wasChecked = snapshot.checkedInputs.get(input.id);
    if (wasChecked !== undefined) input.checked = wasChecked;
  }
};

const interactive = "summary, a, button, input, label, select, textarea";

/**
 * Closes an open `<details>` inside `.prose-internal-states` when the user
 * clicks its body content, unless they are selecting text or clicking a control.
 */
export const closeInternalStateOnBodyClick = (event: MouseEvent) => {
  if (event.defaultPrevented || !(event.target instanceof Element)) return;
  if (event.target.closest(interactive) !== null) return;
  const selection = globalThis.getSelection?.();
  if (selection !== null && selection !== undefined && selection.toString() !== "") return;
  const details = event.target.closest("details");
  if (details === null || !details.open || details.closest(".prose-internal-states") === null) {
    return;
  }
  details.open = false;
};

const RenderProse = Mount.make(
  "RenderProse",
  { args: { html: Schema.String } },
  (node: HTMLElement, args, changes) =>
    Effect.acquireRelease(
      Effect.sync(() => {
        applyHtmlPreservingState(node, args.html);
        node.addEventListener("click", closeInternalStateOnBodyClick);
      }),
      () =>
        Effect.sync(() => {
          node.removeEventListener("click", closeInternalStateOnBodyClick);
        }),
    ).pipe(
      Effect.andThen(
        Stream.runForEach(changes, ({ html }) =>
          Effect.sync(() => {
            applyHtmlPreservingState(node, html);
          }),
        ),
      ),
      Effect.andThen(Effect.never),
      Effect.as(Component.noop),
    ),
);

/** A block of roleplay prose and rendered template HTML from Markdown. */
export const Prose = <M>(h: Html.H<M>, rendered: Rendered, className?: string) => {
  const base = h.div
    .class(cn("prose-chat", className))
    .onMount(RenderProse({ html: rendered.html }));
  return rendered.scope === "" ? base : base.attr("data-prose-scope", rendered.scope);
};
