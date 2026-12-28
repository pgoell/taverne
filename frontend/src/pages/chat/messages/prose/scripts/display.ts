import type { Display_Substitution } from "../../../../../api/generated.ts";

/** A regex script that changes how a message is shown and nothing it stores. */
export interface DisplayScript {
  readonly id?: string | undefined;
  readonly name?: string | undefined;
  readonly find: string;
  readonly replace: string;
  readonly trim: ReadonlyArray<string>;
  readonly placement: ReadonlyArray<number>;
  readonly min_depth?: number | null | undefined;
  readonly max_depth?: number | null | undefined;
  readonly substitute: Display_Substitution;
}

/**
 * Where a text is shown, as SillyTavern's `regex_placement` numbers it: what
 * the user writes, what the model answers, and its reasoning.
 */
export type Placement = 1 | 2 | 6;

/** What a chat shows its messages through: its display scripts, and who `{{char}}` and `{{user}}` name. */
export interface Display {
  readonly scripts: ReadonlyArray<DisplayScript>;
  readonly char: string;
  readonly user: string;
}

/** Where a text is, for the scripts to choose by. */
export interface Where {
  readonly placement: Placement;
  /** How many messages are newer than this one; the newest is 0. None for a hidden message, which every depth takes. */
  readonly depth: number | undefined;
}

type Shown = Display & Where;

const names = (shown: Shown) =>
  new Map([
    ["{{char}}", shown.char],
    ["<bot>", shown.char],
    ["<char>", shown.char],
    ["{{user}}", shown.user],
    ["<user>", shown.user],
  ]);

const macro = /\{\{char\}\}|\{\{user\}\}|<bot>|<char>|<user>/gi;

const substitute = (text: string, shown: Shown, each: (value: string) => string = (v) => v) => {
  const known = names(shown);
  return text.replace(macro, (found) => each(known.get(found.toLowerCase()) ?? found));
};

/**
 * `sanitizeRegexMacro` in SillyTavern's regex engine
 * (public/scripts/extensions/regex/engine.js): a name with every character
 * that means something in a pattern escaped.
 */
const escapes: Record<string, string> = {
  "\n": "\\n",
  "\r": "\\r",
  "\t": "\\t",
  "\v": "\\v",
  "\f": "\\f",
  "\0": "\\0",
};
const escapeSyntax = (value: string) =>
  value.replaceAll(/[\n\r\t\v\f\0.^$*+?{}[\]\\/|()]/gs, (c) => escapes[c] ?? `\\${c}`);

type ParsedPattern =
  | { readonly ok: true; readonly regex: RegExp }
  | { readonly ok: false; readonly reason: string };

/**
 * `regexFromString` in SillyTavern's public/scripts/utils.js: `/body/flags`,
 * or the whole text as a pattern where the flags are not a set of known ones.
 */
const parsePattern = (source: string): ParsedPattern => {
  if (source.trim() === "") return { ok: false, reason: "Empty pattern" };
  try {
    const parts = source.match(/(\/?)(.+)\1([a-z]*)/i);
    if (parts === null) return { ok: false, reason: "Invalid pattern" };
    const [, , body = "", flags = ""] = parts;
    const regex =
      flags !== "" && !/^(?!.*?(.).*?\1)[gmixXsuUAJ]+$/.test(flags)
        ? new RegExp(source)
        : new RegExp(body, flags);
    return { ok: true, regex };
  } catch (error) {
    return {
      ok: false,
      reason: error instanceof Error ? error.message : "Invalid regular expression",
    };
  }
};

const patternOf = (source: string): RegExp | undefined => {
  const parsed = parsePattern(source);
  return parsed.ok ? parsed.regex : undefined;
};

/** Returns a human-readable error if `source` does not compile as a JS regex, else undefined. */
export const regexProblem = (source: string): string | undefined => {
  const parsed = parsePattern(source);
  return parsed.ok ? undefined : parsed.reason;
};

const compiled = new Map<string, RegExp | undefined>();
const KEPT = 200;

const compile = (source: string) => {
  if (!compiled.has(source)) {
    if (compiled.size >= KEPT) compiled.clear();
    compiled.set(source, patternOf(source));
  }
  return compiled.get(source);
};

const runs = (script: DisplayScript, shown: Shown) => {
  const { min_depth: min, max_depth: max } = script;
  if (shown.depth === undefined) return script.placement.includes(shown.placement);
  if (typeof min === "number" && min >= -1 && shown.depth < min) return false;
  if (typeof max === "number" && max >= 0 && shown.depth > max) return false;
  return script.placement.includes(shown.placement);
};

/**
 * The depth of each of a run of messages, oldest first, for display scripts:
 * counted over the messages that are not hidden, as SillyTavern's
 * `messageFormatting` counts it, with none for a hidden one. `unseen` newer
 * messages past the run count as shown.
 */
export const depthsOf = (hidden: ReadonlyArray<boolean>, unseen: number) => {
  let newer = unseen;
  const depths: Array<number | undefined> = [];
  for (let at = hidden.length - 1; at >= 0; at--) {
    depths[at] = hidden[at] === true ? undefined : newer++;
  }
  return depths;
};

const reference = /\$(\d+)|\$<([^>]+)>/g;

/**
 * One script over `text`, as `runRegexScript` runs it: `{{match}}` is `$0`,
 * `$n` and `$<name>` are the groups less the trim strings, and the macros in
 * what comes out are resolved.
 */
const run = (script: DisplayScript, text: string, shown: Shown) => {
  if (script.find === "" || text === "") return text;
  const find =
    script.substitute === "none"
      ? script.find
      : substitute(script.find, shown, script.substitute === "escaped" ? escapeSyntax : undefined);
  const pattern = compile(find);
  if (pattern === undefined) return text;
  const trim = (value: string) =>
    script.trim.reduce((kept, cut) => kept.replaceAll(substitute(cut, shown), ""), value);
  const replace = script.replace.replace(/\{\{match\}\}/gi, "$0");
  pattern.lastIndex = 0;
  return text.replace(pattern, (...args: Array<unknown>) => {
    const last = args.at(-1);
    const groups =
      typeof last === "object" && last !== null ? (last as Record<string, unknown>) : {};
    const filled = replace.replaceAll(reference, (_whole, number?: string, name?: string) => {
      const value = number !== undefined ? args[Number(number)] : groups[name ?? ""];
      return value ? trim(String(value)) : "";
    });
    return substitute(filled, shown);
  });
};

/** `text` after every script of `through` that runs where it is shown, in their order. */
export const display = (text: string, through: Display, where: Where): string => {
  const shown = { ...through, ...where };
  return through.scripts.reduce(
    (changed, script) => (runs(script, shown) ? run(script, changed, shown) : changed),
    text,
  );
};
