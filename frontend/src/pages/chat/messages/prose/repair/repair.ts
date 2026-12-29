import { isColourTag } from "../tags/tags.ts";
import { repairSpeechTags } from "./speech.ts";

interface Segment {
  readonly kind: "prose" | "fence";
  readonly text: string;
}

const outerFenceOpen = /^([`~]{3,})[ \t]*(?:markdown|md)[ \t]*\r?\n([\s\S]*)$/;
const fenceOpenLine = /^ {0,3}(`{3,}|~{3,})/;

/** Unwraps a reply accidentally wrapped whole in a single markdown fence. */
const unwrapOuterFence = (text: string, streaming: boolean): string => {
  if (streaming) return text;
  const trimmed = text.trim();
  const opened = outerFenceOpen.exec(trimmed);
  if (opened === null) return text;
  const [, fence = "", rest = ""] = opened;
  const closePattern = new RegExp(`^ {0,3}${fence[0]}{${fence.length},}[ \\t]*$`);
  const lines = rest.split(/\r?\n/);
  const last = lines.at(-1) ?? "";
  if (!closePattern.test(last)) return text;
  const body = lines.slice(0, -1);
  if (body.some((line) => closePattern.test(line))) return text;
  return body.join("\n");
};

/** Splits text into fenced code blocks and prose segments, closing an unclosed fence at EOF. */
const splitFences = (text: string, streaming: boolean): ReadonlyArray<Segment> => {
  const lines = text.split("\n");
  const segments: Array<Segment> = [];
  let buffer: Array<string> = [];
  let openFence: { readonly mark: string; readonly close: RegExp } | undefined;

  const flush = (kind: "prose" | "fence") => {
    if (buffer.length === 0) return;
    segments.push({ kind, text: buffer.join("\n") });
    buffer = [];
  };

  for (const line of lines) {
    if (openFence !== undefined) {
      buffer.push(line);
      if (openFence.close.test(line)) {
        flush("fence");
        openFence = undefined;
      }
      continue;
    }
    const found = fenceOpenLine.exec(line)?.[1];
    if (found !== undefined) {
      flush("prose");
      openFence = {
        mark: found,
        close: new RegExp(`^ {0,3}${found[0]}{${found.length},}[ \\t]*$`),
      };
      buffer.push(line);
      continue;
    }
    buffer.push(line);
  }
  if (openFence !== undefined) {
    if (!streaming) buffer.push(openFence.mark);
    flush("fence");
  } else {
    flush("prose");
  }
  return segments;
};

const inlineCodePattern = /(`+)([^`\n]+?)\1/g;

/** Runs `transform` only on text outside balanced inline code spans. */
const outsideInlineCode = (text: string, transform: (chunk: string) => string): string => {
  let out = "";
  let cursor = 0;
  for (const match of text.matchAll(inlineCodePattern)) {
    const at = match.index ?? 0;
    if (at > cursor) out += transform(text.slice(cursor, at));
    out += match[0];
    cursor = at + match[0].length;
  }
  if (cursor < text.length) out += transform(text.slice(cursor));
  return out;
};

const unclosedComment = (text: string, streaming: boolean): string => {
  let out = "";
  let cursor = 0;
  while (cursor < text.length) {
    const open = text.indexOf("<!--", cursor);
    if (open === -1) {
      out += text.slice(cursor);
      break;
    }
    const close = text.indexOf("-->", open + 4);
    if (close !== -1) {
      out += text.slice(cursor, close + 3);
      cursor = close + 3;
      continue;
    }
    const newline = text.indexOf("\n", open + 4);
    if (newline === -1) {
      out += streaming ? text.slice(cursor) : `${text.slice(cursor)} -->`;
      break;
    }
    out += `${text.slice(cursor, newline)} -->`;
    cursor = newline;
  }
  return out;
};

const styleOpenPattern = /<style\b[^>]*>/gi;
const styleClosePattern = /<\/style\s*>/gi;

const repairUnclosedStyle = (text: string, streaming: boolean): string => {
  styleOpenPattern.lastIndex = 0;
  let out = "";
  let cursor = 0;
  let match = styleOpenPattern.exec(text);
  while (match !== null) {
    const afterOpen = match.index + match[0].length;
    styleClosePattern.lastIndex = afterOpen;
    const closed = styleClosePattern.exec(text);
    if (closed !== null) {
      out += text.slice(cursor, closed.index + closed[0].length);
      cursor = closed.index + closed[0].length;
      styleOpenPattern.lastIndex = cursor;
      match = styleOpenPattern.exec(text);
      continue;
    }
    const rest = text.slice(afterOpen);
    const lastBrace = rest.lastIndexOf("}");
    if (lastBrace !== -1 && (!streaming || /\n[ \t]*\n/.test(rest.slice(lastBrace + 1)))) {
      const cut = afterOpen + lastBrace + 1;
      out += `${text.slice(cursor, cut)}</style>${text.slice(cut)}`;
    } else if (!streaming) {
      out += text.slice(cursor, match.index) + rest;
    } else {
      out += text.slice(cursor);
    }
    return out;
  }
  return out + text.slice(cursor);
};

const styleBlockPattern = /<style\b[^>]*>[\s\S]*?<\/style\s*>/gi;

/** Runs `transform` only on text outside balanced `<style>…</style>` blocks. */
const outsideStyleBlocks = (text: string, transform: (chunk: string) => string): string => {
  let out = "";
  let cursor = 0;
  for (const match of text.matchAll(styleBlockPattern)) {
    const at = match.index ?? 0;
    if (at > cursor) out += transform(text.slice(cursor, at));
    out += match[0];
    cursor = at + match[0].length;
  }
  if (cursor < text.length) out += transform(text.slice(cursor));
  return out;
};

const unclosedSummaryPattern = /(<summary\b[^>]*>)([^\n<]+?)(?=\n|<\/?details\b|$)/gi;

const repairUnclosedSummary = (text: string, streaming: boolean): string =>
  text.replace(unclosedSummaryPattern, (whole, open: string, body: string, offset: number) => {
    const end = offset + whole.length;
    if (streaming && end === text.length) return whole;
    if (/^<\/summary\s*>/i.test(text.slice(end))) return whole;
    return `${open}${body}</summary>`;
  });

const singleLineOpenTag = /<([A-Za-z][\w:-]*)([ \t]+[^>\n]+)(\/?>)/g;

const unclosedAttrQuote = (attrs: string): '"' | "'" | undefined => {
  let quote: '"' | "'" | undefined;
  let sawEquals = false;
  for (const ch of attrs) {
    if (quote !== undefined) {
      if (ch === quote) quote = undefined;
    } else if (ch === "=") {
      sawEquals = true;
    } else if ((ch === '"' || ch === "'") && sawEquals) {
      quote = ch;
      sawEquals = false;
    } else if (ch !== " " && ch !== "\t") {
      sawEquals = false;
    }
  }
  return quote;
};

/** Closes a missing attribute quote right before `>` so following dialogue is not swallowed. */
const repairAttributeQuotes = (text: string): string =>
  text.replace(singleLineOpenTag, (whole, name: string, attrs: string, close: string) => {
    const quote = unclosedAttrQuote(attrs);
    return quote === undefined ? whole : `<${name}${attrs}${quote}${close}`;
  });

const escapedTags = new Set(["internal_states", "details", "summary"]);
const shouldUnescapeTag = (name: string) =>
  isColourTag(name) || escapedTags.has(name.toLowerCase());

const repairEscapedTags = (text: string): string =>
  text
    .replace(/\\<(\/?)([A-Za-z][\w:-]*)\\>/g, (whole, slash: string, name: string) =>
      shouldUnescapeTag(name) ? `<${slash}${name}>` : whole,
    )
    .replace(/&lt;(\/?)([A-Za-z][\w:-]*)&gt;/g, (whole, slash: string, name: string) =>
      shouldUnescapeTag(name) ? `<${slash}${name}>` : whole,
    );

const stripProtectedForCounting = (prose: string): string =>
  outsideStyleBlocks(prose, (chunk) =>
    outsideInlineCode(chunk, (part) => part).replace(inlineCodePattern, ""),
  ).replace(styleBlockPattern, "");

const unclosedContainerCount = (segments: ReadonlyArray<Segment>, tag: string): number => {
  const openPattern = new RegExp(`<${tag}(?=[\\s/>])`, "gi");
  const closePattern = new RegExp(`</${tag}\\s*>`, "gi");
  let opens = 0;
  let closes = 0;
  for (const segment of segments) {
    if (segment.kind !== "prose") continue;
    const visible = stripProtectedForCounting(segment.text);
    opens += visible.match(openPattern)?.length ?? 0;
    closes += visible.match(closePattern)?.length ?? 0;
  }
  return Math.max(0, opens - closes);
};

const appendMissingContainers = (
  joined: string,
  segments: ReadonlyArray<Segment>,
  streaming: boolean,
): string => {
  if (streaming) return joined;
  let out = joined;
  for (const tag of ["details", "internal_states"]) {
    const missing = unclosedContainerCount(segments, tag);
    if (missing > 0) out += `\n${`</${tag}>`.repeat(missing)}`;
  }
  return out;
};

const tableLine = /^[ \t]*\|/;
const bulletLine = /^[ \t]*(?:[-*+•]|\d{1,3}[.)])[ \t]+/;
const starBullet = /^[ \t]*\*[ \t]+\S/;
const doubledQuotes = /(^|[\s(>])""([^"\n]+?)""(?=$|[\s<.,!?;:)\-—–])/g;

const repairDoubledQuotes = (text: string): string => text.replace(doubledQuotes, '$1"$2"');

/** Prepends a missing opening `"` when a line opens with unquoted speech ending in `." `. */
const repairOrphanClosingQuote = (line: string): string => {
  const stripped = line.replace(/<[^>]+>/g, "");
  const straightQuotes = stripped.match(/(?<!\d)"/g)?.length ?? 0;
  if (straightQuotes % 2 === 0 || stripped.includes("“")) return line;
  const leadingTag = /^(?:<[A-Za-z][\w:-]*>[ \t]*)*/.exec(line)?.[0] ?? "";
  const rest = line.slice(leadingTag.length);
  if (/^[ \t]*["“]/.test(rest)) return line;
  const firstQuote = /^([^"“<\n]{2,}?[.!?…,—–])"(?=[ \t]+\S|<\/[A-Za-z])/.exec(rest);
  if (firstQuote === null) return line;
  return `${leadingTag}"${rest}`;
};

const paddedBold = /(^|[\s(>["“'‘])(\*\*)[ \t]+([^*\n]+?)[ \t]+(\*\*)(?=$|[\s<.,!?;:)\]'"”’\-—–])/g;
const paddedItalic =
  /(^|[\s(>["“'‘])(\*)[ \t]+([^\s*\d][^*\n]*?[^\s*])[ \t]+(\*)(?=$|[\s<.,!?;:)\]'"”’\-—–])/g;
const mismatchOpenBold =
  /(^|[\s(>["“'‘])\*\*([^\s*][^*\n]*?[^\s*])\*(?!\*)(?=$|[\s<.,!?;:)\]'"”’\-—–])/g;
const mismatchOpenItalic =
  /(^|[\s(>["“'‘])(?<!\*)\*([^\s*][^*\n]*?[^\s*])\*\*(?!\*)(?=$|[\s<.,!?;:)\]'"”’\-—–])/g;
const stuckItalicPunct = /(\*[^\n*]+?["”'’!?.,—–])\*([A-Za-z])/g;

const countUnescapedSingleStars = (text: string): number => {
  const cleaned = text
    .replace(/<[^>]+>/g, "")
    .replace(/\\\*/g, "")
    .replace(/\*\*/g, "");
  return cleaned.match(/\*/g)?.length ?? 0;
};

/** Closes a leading unclosed `*action*` right before dialogue on the same paragraph. */
const repairUnclosedLeadingItalic = (line: string, streaming: boolean, isLast: boolean): string => {
  if (tableLine.test(line) || bulletLine.test(line)) return line;
  if (!/^[ \t]*\*(?!\*|\s)/.test(line)) return line;
  if (countUnescapedSingleStars(line) % 2 === 0) return line;
  const beforeDialogue = /^([ \t]*\*[^*\n]+?[.!?…—–,])([ \t]+(?:<[A-Za-z][\w:-]*>)?["“])/.exec(
    line,
  );
  if (beforeDialogue === null) return line;
  const [, action = "", sep = ""] = beforeDialogue;
  const after = line.slice(action.length + sep.length);
  if (streaming && isLast && !/["”]/.test(after)) return line;
  return `${action}*${sep}${after}`;
};

const repairTextRuns = (line: string, fn: (run: string) => string): string => {
  let out = "";
  let cursor = 0;
  for (const match of line.matchAll(/<[^>]+>/g)) {
    const at = match.index ?? 0;
    if (at > cursor) out += fn(line.slice(cursor, at));
    out += match[0];
    cursor = at + match[0].length;
  }
  if (cursor < line.length) out += fn(line.slice(cursor));
  return out;
};

const repairLineQuotes = (text: string): string =>
  text
    .split("\n")
    .map((line) =>
      tableLine.test(line)
        ? line
        : repairOrphanClosingQuote(repairTextRuns(line, repairDoubledQuotes)),
    )
    .join("\n");

const inStarList = (lines: ReadonlyArray<string>, index: number): boolean =>
  starBullet.test(lines[index] ?? "") &&
  (starBullet.test(lines[index - 1] ?? "") || starBullet.test(lines[index + 1] ?? ""));

const repairEmphasis = (text: string, streaming: boolean): string => {
  const lines = text.split("\n");
  return lines
    .map((line, index) => {
      if (tableLine.test(line)) return line;
      const isLast = index === lines.length - 1;
      const starList = inStarList(lines, index);
      const next = repairTextRuns(line, (run) => {
        let fixed = run.replace(paddedBold, "$1$2$3$4");
        if (!starList) fixed = fixed.replace(paddedItalic, "$1$2$3$4");
        fixed = fixed.replace(mismatchOpenBold, "$1**$2**");
        fixed = fixed.replace(mismatchOpenItalic, "$1*$2*");
        fixed = fixed.replace(stuckItalicPunct, "$1* $2");
        return fixed;
      });
      return repairUnclosedLeadingItalic(next, streaming, isLast);
    })
    .join("\n");
};

const repairProseSegment = (segment: string, streaming: boolean): string => {
  let out = unclosedComment(segment, streaming);
  out = repairUnclosedStyle(out, streaming);
  out = outsideStyleBlocks(out, (chunk) => {
    let fixed = repairUnclosedSummary(chunk, streaming);
    fixed = outsideInlineCode(fixed, (part) => {
      let cleaned = repairAttributeQuotes(part);
      cleaned = repairEscapedTags(cleaned);
      cleaned = repairLineQuotes(cleaned);
      return cleaned;
    });
    fixed = repairSpeechTags(fixed, streaming);
    fixed = outsideInlineCode(fixed, (part) => repairEmphasis(part, streaming));
    return fixed;
  });
  return out;
};

/**
 * Closes a trailing unclosed `<internal_states>` block once the reply has
 * finished so preset display scripts targeting that tag still match.
 */
export const closeInternalStates = (text: string, streaming = false): string => {
  if (streaming || text === "") return text;
  const missing = unclosedContainerCount(splitFences(text, true), "internal_states");
  return missing > 0 ? `${text}\n${"</internal_states>".repeat(missing)}` : text;
};

/**
 * Repairs common LLM formatting mistakes (unclosed or mismatched colour speech
 * tags, broken HTML comments/styles/summaries/attributes, accidental outer
 * Markdown fences, padded or unbalanced emphasis, and stray dialogue quotes)
 * without altering fenced or inline code. While `streaming` is true, open
 * trailing constructs at the end of the reply stay open until finished.
 */
export const repairProse = (text: string, streaming = false): string => {
  if (text === "") return text;
  const unwrapped = unwrapOuterFence(text, streaming);
  const repaired = splitFences(unwrapped, streaming).map((segment) =>
    segment.kind === "fence"
      ? segment
      : { kind: "prose" as const, text: repairProseSegment(segment.text, streaming) },
  );
  return appendMissingContainers(
    repaired.map((segment) => segment.text).join("\n"),
    repaired,
    streaming,
  );
};
