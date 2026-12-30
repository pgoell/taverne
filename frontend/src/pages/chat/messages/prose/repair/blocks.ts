/**
 * The tags whose balanced element showdown, SillyTavern's Markdown converter,
 * passes through whole (`blockTags` in its `hashHTMLBlocks`), plus `<details>`,
 * `<summary>`, `<main>`, `<style>` and standalone custom block tags such as
 * `<internal_states>`.
 */
const blockStart =
  /^ {0,3}<(address|article|aside|blockquote|details|div|dl|figure|footer|form|h[1-6]|header|hgroup|main|nav|ol|p|section|style|summary|table|ul)\b/i;

/** HTML void and inline-only tags that never open a multi-line container block. */
const nonBlockTags = new Set([
  "a",
  "abbr",
  "area",
  "audio",
  "b",
  "base",
  "big",
  "br",
  "button",
  "cite",
  "code",
  "col",
  "del",
  "em",
  "embed",
  "font",
  "hr",
  "i",
  "img",
  "input",
  "ins",
  "kbd",
  "label",
  "link",
  "mark",
  "meta",
  "meter",
  "param",
  "progress",
  "q",
  "s",
  "small",
  "source",
  "span",
  "strong",
  "sub",
  "sup",
  "time",
  "track",
  "u",
  "video",
  "wbr",
]);

const standaloneCustom = /^ {0,3}<([a-z][\w:-]*)(?:\s[^>]*)?>[ \t]*$/i;

const fenceStart = /^ {0,3}(`{3,}|~{3,})/;

const blank = /^[ \t]*$/;

/** An empty comment keeps a line in a `<pre>` and is gone once sanitized. */
const keptLine = "<!---->";

type State =
  | { readonly kind: "text" }
  | { readonly kind: "fence"; readonly close: RegExp }
  | {
      readonly kind: "block";
      readonly tag: string;
      readonly depth: number;
      readonly pre: number;
      readonly closed: boolean;
    };

const text: State = { kind: "text" };

const escapePattern = (value: string) => value.replaceAll(/[.*+?^${}()|[\]\\]/g, "\\$&");

interface TagPatterns {
  readonly open: RegExp;
  readonly close: RegExp;
}

const MAX_TAG_PATTERNS = 256;
const tagPatterns = new Map<string, TagPatterns>();

const patternsFor = (tag: string): TagPatterns => {
  const known = tagPatterns.get(tag);
  if (known !== undefined) return known;
  const safe = escapePattern(tag);
  const built: TagPatterns = {
    open: new RegExp(`<${safe}(?=[\\s/>])`, "gi"),
    close: new RegExp(`</${safe}\\s*>`, "gi"),
  };
  if (tagPatterns.size >= MAX_TAG_PATTERNS) tagPatterns.clear();
  tagPatterns.set(tag, built);
  return built;
};

const count = (line: string, pattern: RegExp) => {
  let n = 0;
  pattern.lastIndex = 0;
  while (pattern.exec(line) !== null) n++;
  return n;
};

const nesting = (line: string, tag: string) => {
  if (!line.includes("<")) return 0;
  const { open, close } = patternsFor(tag);
  return count(line, open) - count(line, close);
};

const inBlock = (tag: string, depth: number, pre: number, closed: boolean): State =>
  depth > 0 ? { kind: "block", tag, depth, pre, closed } : text;

const openingTag = (line: string): string | undefined => {
  const known = blockStart.exec(line)?.[1]?.toLowerCase();
  if (known !== undefined) return known;
  if (line.trimEnd().endsWith("/>")) return undefined;
  const custom = standaloneCustom.exec(line)?.[1]?.toLowerCase();
  return custom !== undefined && !nonBlockTags.has(custom) ? custom : undefined;
};

/** Whether `tag` opened at `start` closes before the end of `lines`. */
const closesLater = (
  lines: ReadonlyArray<string>,
  start: number,
  tag: string,
  initialDepth: number,
): boolean => {
  let depth = initialDepth;
  for (let i = start + 1; i < lines.length; i++) {
    depth += nesting(lines[i] ?? "", tag);
    if (depth <= 0) return true;
  }
  return false;
};

/** Whether the next non-blank line after `index` is unindented prose rather than HTML or indented block content. */
const proseFollows = (lines: ReadonlyArray<string>, index: number): boolean => {
  for (let i = index + 1; i < lines.length; i++) {
    const line = lines[i] ?? "";
    if (blank.test(line)) continue;
    return !/^(?:[ \t]{2,}|<)/.test(line);
  }
  return false;
};

const step = (
  state: State,
  line: string,
  lines: ReadonlyArray<string>,
  index: number,
): readonly [State, string | undefined] => {
  switch (state.kind) {
    case "fence":
      return [state.close.test(line) ? text : state, line];
    case "block": {
      const pre = state.pre + nesting(line, "pre");
      const next = inBlock(state.tag, state.depth + nesting(line, state.tag), pre, state.closed);
      if (!blank.test(line)) return [next, line];
      if (!state.closed && state.pre === 0 && proseFollows(lines, index)) return [text, line];
      return [next, state.pre > 0 ? keptLine : undefined];
    }
    case "text": {
      const fence = fenceStart.exec(line)?.[1];
      if (fence !== undefined) {
        return [
          { kind: "fence", close: new RegExp(`^ {0,3}${fence[0]}{${fence.length},}\\s*$`) },
          line,
        ];
      }
      const tag = openingTag(line);
      if (tag === undefined) return [text, line];
      const depth = nesting(line, tag);
      const closed = depth <= 0 || closesLater(lines, index, tag, depth);
      return [inBlock(tag, depth, nesting(line, "pre"), closed), line];
    }
  }
};

/**
 * Drops the blank lines inside each balanced block element, such as a `<div>`
 * that draws a phone or a `<details>` tracker, so markdown-it reads it as one
 * HTML block as showdown does. Void elements, self-closing tags and unclosed
 * blocks are left alone so they never swallow following paragraphs.
 */
export const keepBlocksWhole = (markdown: string): string => {
  let state: State = text;
  const source = markdown.split("\n");
  const lines: Array<string> = [];
  for (let index = 0; index < source.length; index++) {
    const line = source[index] ?? "";
    const [next, kept] = step(state, line, source, index);
    if (kept !== undefined) lines.push(kept);
    state = next;
  }
  return lines.join("\n");
};

const skipInlineMarkdown =
  "pre, code, style, svg, summary, p, li, td, th, caption, dt, dd, blockquote, a, h1, h2, h3, h4, h5, h6";
const inlineMarkdown =
  /(\*\*(?!\s)([^*\n]+?)(?<!\s)\*\*|\*(?!\s)([^*\n]+?)(?<!\s)\*|`([^`\n]+?)`)/g;

const inlineNodes = (document: Document, raw: string): ReadonlyArray<Node> => {
  const nodes: Array<Node> = [];
  let cursor = 0;
  for (const match of raw.matchAll(inlineMarkdown)) {
    const at = match.index ?? 0;
    if (at > cursor) nodes.push(document.createTextNode(raw.slice(cursor, at)));
    const tag = match[2] !== undefined ? "strong" : match[3] !== undefined ? "em" : "code";
    const element = document.createElement(tag);
    element.textContent = match[2] ?? match[3] ?? match[4] ?? "";
    nodes.push(element);
    cursor = at + match[0].length;
  }
  if (cursor < raw.length) nodes.push(document.createTextNode(raw.slice(cursor)));
  return nodes;
};

/**
 * Renders unambiguous inline Markdown (`**bold**`, `*italic*`, `` `code` ``)
 * left raw inside HTML blocks such as `<details>` or `<div class="card">`
 * because CommonMark treats HTML blocks as opaque. Skips elements markdown-it
 * already parsed (`p`, `li`, `td`, `th`, headings, etc.) and builds text-only
 * DOM elements directly, never reparsing HTML.
 */
export const renderHtmlBlockMarkdown = (fragment: DocumentFragment) => {
  const document = fragment.ownerDocument;
  const walker = document.createTreeWalker(fragment, NodeFilter.SHOW_TEXT);
  const targets: Array<Text> = [];
  while (walker.nextNode()) {
    const node = walker.currentNode as Text;
    const parent = node.parentElement;
    if (
      parent !== null &&
      parent.closest(skipInlineMarkdown) === null &&
      inlineMarkdown.test(node.data)
    ) {
      targets.push(node);
    }
    inlineMarkdown.lastIndex = 0;
  }
  for (const node of targets) {
    node.replaceWith(...inlineNodes(document, node.data));
  }
};
