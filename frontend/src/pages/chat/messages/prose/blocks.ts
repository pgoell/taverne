/**
 * The tags whose balanced element showdown, SillyTavern's Markdown converter,
 * passes through whole (`blockTags` in its `hashHTMLBlocks`), less those
 * markdown-it already reads to their end and those a message cannot keep.
 */
const blockStart =
  /^ {0,3}<(address|article|aside|blockquote|div|dl|figure|footer|h[1-6]|header|hgroup|nav|ol|p|section|table|ul)\b/i;

const fenceStart = /^ {0,3}(`{3,}|~{3,})/;

const blank = /^[ \t]*$/;

/** An empty comment keeps a line in a `<pre>` and is gone once sanitized. */
const keptLine = "<!---->";

type State =
  | { readonly kind: "text" }
  | { readonly kind: "fence"; readonly close: RegExp }
  | { readonly kind: "block"; readonly tag: string; readonly depth: number; readonly pre: number };

const text: State = { kind: "text" };

const count = (line: string, pattern: string) => line.match(new RegExp(pattern, "gi"))?.length ?? 0;

const nesting = (line: string, tag: string) =>
  count(line, `<${tag}\\b`) - count(line, `</${tag}\\s*>`);

const inBlock = (tag: string, depth: number, pre: number): State =>
  depth > 0 ? { kind: "block", tag, depth, pre } : text;

const step = (state: State, line: string): readonly [State, string | undefined] => {
  switch (state.kind) {
    case "fence":
      return [state.close.test(line) ? text : state, line];
    case "block": {
      const pre = state.pre + nesting(line, "pre");
      const next = inBlock(state.tag, state.depth + nesting(line, state.tag), pre);
      if (!blank.test(line)) return [next, line];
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
      const tag = blockStart.exec(line)?.[1]?.toLowerCase();
      if (tag === undefined) return [text, line];
      return [inBlock(tag, nesting(line, tag), nesting(line, "pre")), line];
    }
  }
};

/**
 * Drops the blank lines inside each balanced block element, such as a `<div>`
 * that draws a phone, so markdown-it reads it as one HTML block as showdown
 * does. Otherwise a blank line ends the block, and the indented markup after
 * it reads as a code block (https://spec.commonmark.org/0.31.2/#html-blocks).
 * An element still open at the end stays open, so a reply that is still
 * streaming does not flicker into code.
 */
export const keepBlocksWhole = (markdown: string): string => {
  let state: State = text;
  const lines: Array<string> = [];
  for (const line of markdown.split("\n")) {
    const [next, kept] = step(state, line);
    if (kept !== undefined) lines.push(kept);
    state = next;
  }
  return lines.join("\n");
};
