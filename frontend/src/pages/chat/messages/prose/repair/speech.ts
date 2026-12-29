import { isColourTag } from "../tags/tags.ts";

const spacedColourTag = /<(\/?)[ \t]*([A-Za-z]+)(?:[ \t]*:[ \t]*([A-Za-z][\w-]*))?[ \t]*>/g;
const truncatedColourCloser = /<\/([A-Za-z]+(?::[A-Za-z][\w-]*)?)(?=[ \t]|$|\n)/g;

const normalizeColourTagSyntax = (text: string, streaming: boolean, isLast: boolean): string => {
  const tightened = text.replace(
    spacedColourTag,
    (whole, slash: string, name: string, variant?: string) => {
      if (!isColourTag(name)) return whole;
      return variant === undefined ? `<${slash}${name}>` : `<${slash}${name}:${variant}>`;
    },
  );
  return tightened.replace(truncatedColourCloser, (whole, full: string, offset: number) => {
    if (!isColourTag(full)) return whole;
    const end = offset + whole.length;
    if (streaming && isLast && end === tightened.length) return whole;
    return `</${full}>`;
  });
};

type SpeechToken =
  | { readonly kind: "code"; readonly raw: string }
  | {
      readonly kind: "open";
      readonly raw: string;
      readonly base: string;
      readonly close: string;
      readonly font: boolean;
    }
  | {
      readonly kind: "close";
      readonly raw: string;
      readonly full: string;
      readonly font: boolean;
      readonly shorthand: boolean;
    }
  | { readonly kind: "tag"; readonly raw: string }
  | { readonly kind: "text"; readonly raw: string };

const speechTokenPattern =
  /((`+)[^`\n]+?\2)|<(font)\b[^>]*\bcolor\s*=[^>]*>|(<\/font\s*>)|(<\/>)|<(\/?)([A-Za-z]+(?::[A-Za-z][\w-]*)?)>|(<[^>]+>)/gi;

const classifySpeechMatch = (match: RegExpExecArray): SpeechToken => {
  const [raw, code, , fontOpen, fontClose, shorthand, slash, colourName, otherTag] = match;
  if (code !== undefined) return { kind: "code", raw };
  if (fontOpen !== undefined) {
    return { kind: "open", raw, base: "font", close: "</font>", font: true };
  }
  if (fontClose !== undefined) {
    return { kind: "close", raw, full: "font", font: true, shorthand: false };
  }
  if (shorthand !== undefined) {
    return { kind: "close", raw, full: "", font: false, shorthand: true };
  }
  if (colourName !== undefined && isColourTag(colourName)) {
    const lower = colourName.toLowerCase();
    const base = lower.split(":")[0] ?? lower;
    return slash === "/"
      ? { kind: "close", raw, full: lower, font: false, shorthand: false }
      : { kind: "open", raw, base, close: `</${colourName}>`, font: false };
  }
  return otherTag !== undefined ? { kind: "tag", raw } : { kind: "text", raw };
};

const tokenizeSpeech = (paragraph: string): ReadonlyArray<SpeechToken> => {
  const tokens: Array<SpeechToken> = [];
  let cursor = 0;
  for (const match of paragraph.matchAll(speechTokenPattern)) {
    const at = match.index ?? 0;
    if (at > cursor) tokens.push({ kind: "text", raw: paragraph.slice(cursor, at) });
    tokens.push(classifySpeechMatch(match));
    cursor = at + match[0].length;
  }
  if (cursor < paragraph.length) tokens.push({ kind: "text", raw: paragraph.slice(cursor) });
  return tokens;
};

interface OpenSpeech {
  readonly base: string;
  readonly close: string;
  readonly font: boolean;
  hasContent: boolean;
  inQuote: boolean;
  quoteOpened: boolean;
  quoteCloseAt: number | undefined;
}

const closerAheadBeforeOpener = (
  tokens: ReadonlyArray<SpeechToken>,
  from: number,
  font: boolean,
): boolean => {
  for (let i = from; i < tokens.length; i++) {
    const token = tokens[i];
    if (token === undefined) break;
    if (token.kind === "open") return false;
    if (token.kind === "close") return font ? token.font : !token.font || token.shorthand;
  }
  return false;
};

const hasTrailingContent = (
  tokens: ReadonlyArray<SpeechToken>,
  index: number,
  rest: string,
  openBase: string,
): boolean => {
  if (rest.trim() !== "") return true;
  for (let i = index + 1; i < tokens.length; i++) {
    const next = tokens[i];
    if (next === undefined) break;
    if (next.kind === "close") return false;
    if (next.kind === "open" && next.base === openBase) return false;
    if (next.raw.trim() !== "") return true;
  }
  return false;
};

const wrapPrecedingQuote = (out: string, openTag: string, closeTag: string): string | undefined => {
  const trailingSpace = /[ \t]*$/.exec(out)?.[0] ?? "";
  const body = out.slice(0, out.length - trailingSpace.length);
  const last = body.at(-1);
  if (last !== '"' && last !== "”") return undefined;
  const opener = last === "”" ? "“" : '"';
  let start = -1;
  for (let i = body.length - 2; i >= 0; i--) {
    const ch = body[i];
    if (ch === ">") break;
    if (ch === opener && (opener !== '"' || i === 0 || !/\d/.test(body[i - 1] ?? ""))) {
      start = i;
      break;
    }
  }
  if (start === -1) return undefined;
  return `${body.slice(0, start)}${openTag}${body.slice(start)}${trailingSpace}${closeTag}`;
};

interface SpeechState {
  out: string;
  open: OpenSpeech | undefined;
}

const closeOpenSpeech = (state: SpeechState) => {
  const held = state.open;
  if (held === undefined) return;
  if (held.quoteCloseAt !== undefined) {
    state.out = `${state.out.slice(0, held.quoteCloseAt)}${held.close}${state.out.slice(held.quoteCloseAt)}`;
  } else {
    state.out += held.close;
  }
  state.open = undefined;
};

const handleOpen = (state: SpeechState, token: Extract<SpeechToken, { readonly kind: "open" }>) => {
  if (state.open !== undefined) {
    if (state.open.base === token.base && state.open.hasContent) {
      state.out += state.open.close;
      state.open = undefined;
      return;
    }
    closeOpenSpeech(state);
  }
  state.open = {
    base: token.base,
    close: token.close,
    font: token.font,
    hasContent: false,
    inQuote: false,
    quoteOpened: false,
    quoteCloseAt: undefined,
  };
  state.out += token.raw;
};

const handleClose = (
  state: SpeechState,
  token: Extract<SpeechToken, { readonly kind: "close" }>,
) => {
  if (state.open !== undefined) {
    const matches = state.open.font ? token.font : !token.font || token.shorthand;
    if (matches) {
      state.out += state.open.close;
      state.open = undefined;
      return;
    }
  }
  if (!token.shorthand && !token.font) {
    const wrapped = wrapPrecedingQuote(state.out, `<${token.full}>`, token.raw);
    if (wrapped !== undefined) state.out = wrapped;
  } else if (token.shorthand) {
    state.out += token.raw;
  }
};

const shouldCloseAfterQuote = (
  tokens: ReadonlyArray<SpeechToken>,
  index: number,
  rest: string,
  open: OpenSpeech,
): boolean =>
  !closerAheadBeforeOpener(tokens, index + 1, open.font) &&
  hasTrailingContent(tokens, index, rest, open.base);

const stepQuoteChar = (
  open: OpenSpeech,
  ch: string,
  prev: string,
): "opened" | "closed" | "none" => {
  if (!open.quoteOpened && (ch === "“" || (ch === '"' && !open.inQuote && !/\d/.test(prev)))) {
    open.inQuote = true;
    open.quoteOpened = true;
    return "opened";
  }
  if (open.inQuote && (ch === "”" || ch === '"')) {
    open.inQuote = false;
    return "closed";
  }
  return "none";
};

const consumeText = (
  state: SpeechState,
  text: string,
  tokens: ReadonlyArray<SpeechToken>,
  index: number,
) => {
  const open = state.open;
  if (open === undefined) {
    state.out += text;
    return;
  }
  for (let j = 0; j < text.length; j++) {
    const ch = text[j] ?? "";
    const prev = j > 0 ? (text[j - 1] ?? "") : (state.out.at(-1) ?? "");
    if (ch.trim() !== "") open.hasContent = true;
    state.out += ch;
    if (stepQuoteChar(open, ch, prev) !== "closed") continue;
    open.quoteCloseAt = state.out.length;
    const rest = text.slice(j + 1);
    if (shouldCloseAfterQuote(tokens, index, rest, open)) {
      state.out += open.close + rest;
      state.open = undefined;
      return;
    }
  }
};

const applySpeechToken = (
  state: SpeechState,
  token: SpeechToken,
  tokens: ReadonlyArray<SpeechToken>,
  index: number,
) => {
  switch (token.kind) {
    case "code":
    case "tag":
      if (state.open !== undefined) state.open.hasContent = true;
      state.out += token.raw;
      return;
    case "open":
      handleOpen(state, token);
      return;
    case "close":
      handleClose(state, token);
      return;
    case "text":
      consumeText(state, token.raw, tokens, index);
  }
};

const repairParagraphSpeech = (paragraph: string, streaming: boolean, isLast: boolean): string => {
  const tokens = tokenizeSpeech(normalizeColourTagSyntax(paragraph, streaming, isLast));
  const state: SpeechState = { out: "", open: undefined };
  for (let i = 0; i < tokens.length; i++) {
    const token = tokens[i];
    if (token !== undefined) applySpeechToken(state, token, tokens, i);
  }
  if (!streaming || !isLast) closeOpenSpeech(state);
  return state.out;
};

/**
 * Repairs unclosed, repeated, mismatched, spaced, truncated, or orphan colour
 * and `<font color>` speech tags paragraph by paragraph.
 */
export const repairSpeechTags = (text: string, streaming: boolean): string => {
  const parts = text.split(/(\n[ \t]*\n+)/);
  const lastProse = parts.length - 1;
  return parts
    .map((part, index) =>
      index % 2 === 1 ? part : repairParagraphSpeech(part, streaming, index === lastProse),
    )
    .join("");
};
