import type { MediaPolicy } from "../../../../../queries/settings/media/ReadExternalMedia.ts";
import { judge, type Verdict } from "../media.ts";
import { customClass, customId } from "../tags/tags.ts";
import { theme } from "./look.ts";

/** An escape in CSS text (https://drafts.csswg.org/css-syntax-3/#consume-escaped-code-point). */
const escapes = /\\(?:([0-9a-f]{1,6})(?:\r\n|\s)?|([\s\S]))/gi;

/**
 * `value` with its escapes read, so `\75rl(` is seen as `url(`. An escaped
 * quote or bracket ends nothing, so it stays inert, and white space goes, as
 * the URL parser strips it (https://url.spec.whatwg.org/#concept-basic-url-parser).
 */
const unescaped = (value: string) =>
  value.replace(escapes, (_escape, hex: string | undefined, literal: string | undefined) => {
    const code = hex === undefined ? undefined : Number.parseInt(hex, 16);
    const char =
      code === undefined
        ? (literal ?? "")
        : code > 0x10ffff
          ? "\ufffd"
          : String.fromCodePoint(code);
    if (char <= " ") return "";
    return /["'()]/.test(char) ? "_" : char;
  });

/** Each ends at its closer or where the text does, which closes it (https://drafts.csswg.org/css-syntax-3/#parse-errors). */
const urls = /url\(\s*(?:"([^"]*)(?:"|$)|'([^']*)(?:'|$)|([^)\s]*))/gi;
const strings = /"([^"]*)(?:"|$)|'([^']*)(?:'|$)/g;

/** Functions whose bare strings are URLs (https://drafts.csswg.org/css-images-4/#image-set-notation). */
const urlStrings = /\b(?:image-set|src)\(/i;

const targets = (text: string): Array<string> => [
  ...[...text.matchAll(urls)].map((match) => match[1] ?? match[2] ?? match[3] ?? ""),
  ...(urlStrings.test(text)
    ? [...text.matchAll(strings)].map((match) => match[1] ?? match[2] ?? "")
    : []),
];

/**
 * Whether `text` loads a URL that cannot be read off it: a string that a
 * `var()` brings in, or one next to a comment, whose quotes pair up with real ones.
 */
const unreadable = (text: string) =>
  (urlStrings.test(text) && /var\(/i.test(text)) ||
  (/url\(|image-set\(|src\(/i.test(text) && text.includes("/*"));

const worst = (verdicts: ReadonlyArray<Verdict>): Verdict =>
  verdicts.includes("drop") ? "drop" : verdicts.includes("hold") ? "hold" : "load";

const judgeText = (value: string, policy: MediaPolicy): Verdict => {
  const text = unescaped(value);
  if (policy === "blocked" && unreadable(text)) return "hold";
  return worst(targets(text).map((src) => judge(src, policy)));
};

/**
 * Drops what could still bring in a refused URL no longhand shows: a shorthand
 * that holds a `var()` reads as empty from each of its longhands
 * (https://drafts.csswg.org/css-variables-1/#variables-in-shorthands), and
 * only the text of the whole block shows its value.
 */
const dropHidden = (style: CSSStyleDeclaration, policy: MediaPolicy): boolean => {
  const verdict = judgeText(style.cssText, policy);
  if (verdict === "load") return false;
  const hidden = Array.from(style).filter((name) => {
    const value = unescaped(style.getPropertyValue(name));
    return name.startsWith("--") || value === "" || /var\(/i.test(value);
  });
  for (const name of hidden) style.removeProperty(name);
  return verdict === "hold" && hidden.length > 0;
};

const widths = ["width", "inline-size"];
const widthLimits = new Set(["min-width", "max-width", "min-inline-size", "max-inline-size"]);

/** A number with a unit other than `%`, which may not fit the message. */
const unitLength = /\d[a-z]/i;

const animationNames = (value: string) =>
  value
    .split(",")
    .map((name) => name.trim())
    .map((name) => (name === "none" ? name : customId(name, "")))
    .join(", ");

/**
 * Stops a width set in units at the width the message has, so a phone drawn
 * 400px wide fits a 360px screen. The cap goes on `max-width` and leaves the
 * width alone: a percentage inside `width` would resolve against the content
 * of a box that sizes to its content, and shrink a 70px button to its label
 * (https://drafts.csswg.org/css-sizing-3/#cyclic-percentage-contribution).
 */
const fit = (style: CSSStyleDeclaration) => {
  const set = widths.some((name) => unitLength.test(style.getPropertyValue(name)));
  const capped = ["max-width", "max-inline-size"].some(
    (name) => style.getPropertyValue(name) !== "",
  );
  if (set && !capped) style.setProperty("max-width", "100%");
};

/**
 * Tidies one block of declarations: a URL the policy keeps out goes, widths
 * fit the message, colours and fonts can follow the theme, and an animation
 * names the keyframes a message defines, which [`scopeSheet`] renames. Says
 * whether a URL was held back.
 */
const tidy = (style: CSSStyleDeclaration, policy: MediaPolicy): boolean => {
  let held = false;
  for (const name of Array.from(style)) {
    const value = style.getPropertyValue(name);
    const priority = style.getPropertyPriority(name);
    const verdict = judgeText(value, policy);
    if (verdict !== "load") {
      style.removeProperty(name);
      held ||= verdict === "hold";
    } else if (widthLimits.has(name) && unitLength.test(value)) {
      style.setProperty(name, `min(${value}, 100%)`, priority);
    } else if (name === "animation-name") {
      style.setProperty(name, animationNames(value), priority);
    }
  }
  held = dropHidden(style, policy) || held;
  fit(style);
  theme(style);
  return held;
};

const selectorParts = /("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')|([.#])(-?[_a-zA-Z][\w-]*)/g;

/** Renames each class and per-message id selector to match the sanitized DOM attributes. */
const renameSelectors = (selector: string, scope: string) =>
  selector.replace(
    selectorParts,
    (part, quoted: string | undefined, sigil: string | undefined, name: string | undefined) => {
      if (quoted !== undefined || sigil === undefined || name === undefined) return part;
      if (sigil === ".") return name.startsWith("custom-") ? part : `.${customClass(name)}`;
      return `#${customId(name, scope)}`;
    },
  );

interface Rules {
  readonly cssRules: CSSRuleList;
  deleteRule(index: number): void;
}

const nested = (rule: CSSRule): rule is CSSRule & { readonly style: CSSStyleDeclaration } =>
  "CSSNestedDeclarations" in globalThis && rule instanceof CSSNestedDeclarations;

const tidyStyleRule = (rule: CSSStyleRule, policy: MediaPolicy, scope: string): boolean => {
  rule.selectorText = renameSelectors(rule.selectorText, scope);
  const held = tidy(rule.style, policy);
  return ("cssRules" in rule && tidyRules(rule as Rules, policy, scope)) || held;
};

const tidyKeyframes = (rule: CSSKeyframesRule, policy: MediaPolicy): boolean => {
  rule.name = customId(rule.name, "");
  return [...rule.cssRules]
    .map((frame) => frame instanceof CSSKeyframeRule && tidy(frame.style, policy))
    .includes(true);
};

/**
 * Tidies a rule that styles the message and nothing else: a style rule,
 * keyframes or a condition around them. Any other rule, such as `@import`,
 * `@font-face`, `@property` or `@layer`, reaches past the message and gets
 * `undefined`, to be deleted.
 */
const tidyRule = (rule: CSSRule, policy: MediaPolicy, scope: string): boolean | undefined => {
  if (rule instanceof CSSStyleRule) return tidyStyleRule(rule, policy, scope);
  if (rule instanceof CSSKeyframesRule) return tidyKeyframes(rule, policy);
  if (rule instanceof CSSConditionRule) return tidyRules(rule, policy, scope);
  if (nested(rule)) return tidy(rule.style, policy);
  return undefined;
};

/** Tidies each rule in `rules`, deleting those [`tidyRule`] refuses. */
function tidyRules(rules: Rules, policy: MediaPolicy, scope: string): boolean {
  let held = false;
  for (let index = rules.cssRules.length - 1; index >= 0; index--) {
    const rule = rules.cssRules[index];
    const verdict = rule === undefined ? undefined : tidyRule(rule, policy, scope);
    if (verdict === undefined) rules.deleteRule(index);
    else held ||= verdict;
  }
  return held;
}

/**
 * A message's style sheet, scoped to `.prose-chat` as SillyTavern scopes it
 * to `.mes_text` so a greeting's class rules and `@keyframes` still style
 * later messages, while `#id` selectors are prefixed per message via
 * [`customId`] so pure-CSS tabs stay isolated per message.
 */
const scopeSheetAnew = (css: string, policy: MediaPolicy, scope: string) => {
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(css);
  const held = tidyRules(sheet, policy, scope);
  const rules = [...sheet.cssRules];
  const keyframes = rules.filter((rule) => rule instanceof CSSKeyframesRule);
  const scoped = rules.filter((rule) => !(rule instanceof CSSKeyframesRule));
  const text = [
    ...keyframes.map((rule) => rule.cssText),
    ...(scoped.length > 0
      ? [`@scope (.prose-chat) {\n${scoped.map((rule) => rule.cssText).join("\n")}\n}`]
      : []),
  ].join("\n");
  return { css: text, held };
};

const MAX_SCOPED_SHEETS = 64;

const scopedSheets = new Map<string, { readonly css: string; readonly held: boolean }>();

const scopeSheet = (css: string, policy: MediaPolicy, scope: string) => {
  const key = `${policy}:${scope}:${css}`;
  const sheet = scopedSheets.get(key) ?? scopeSheetAnew(css, policy, scope);
  scopedSheets.delete(key);
  scopedSheets.set(key, sheet);
  if (scopedSheets.size > MAX_SCOPED_SHEETS)
    scopedSheets.delete(scopedSheets.keys().next().value ?? key);
  return sheet;
};

const paintAttributes = ["fill", "stroke"] as const;

const tidyPaintAttributes = (fragment: DocumentFragment, policy: MediaPolicy): boolean => {
  let held = false;
  for (const element of fragment.querySelectorAll("[fill], [stroke]")) {
    for (const name of paintAttributes) {
      const value = element.getAttribute(name);
      if (value === null) continue;
      const verdict = judgeText(value, policy);
      if (verdict !== "load") {
        element.removeAttribute(name);
        held ||= verdict === "hold";
      }
    }
  }
  return held;
};

/**
 * Tidies the styles a message writes, inline and in `<style>`, the way a phone
 * or call screen drawn in a reply needs them. Says whether a URL was held back
 * by `policy`.
 */
export const tidyStyles = (
  fragment: DocumentFragment,
  policy: MediaPolicy,
  scope = "",
): boolean => {
  let held = tidyPaintAttributes(fragment, policy);
  for (const element of fragment.querySelectorAll<HTMLElement>("[style]")) {
    held = tidy(element.style, policy) || held;
    if (element.style.length === 0) element.removeAttribute("style");
  }
  for (const element of fragment.querySelectorAll("style")) {
    const sheet = scopeSheet(element.textContent ?? "", policy, scope);
    held ||= sheet.held;
    if (sheet.css === "") element.remove();
    else element.textContent = sheet.css.replaceAll("</", "<\\/");
  }
  return held;
};
