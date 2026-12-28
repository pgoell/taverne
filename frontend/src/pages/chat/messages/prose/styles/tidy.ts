import type { MediaPolicy } from "../../../../../queries/settings/media/ReadExternalMedia.ts";
import { judge, type Verdict } from "../media.ts";
import { customClass, customId } from "../tags/tags.ts";
import { theme } from "./look.ts";

const urls = /url\(\s*(?:"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)'|([^)\s]*))\s*\)/gi;
const strings = /"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)'/g;

/** Functions whose bare strings are URLs (https://drafts.csswg.org/css-images-4/#image-set-notation). */
const urlStrings = /\b(?:image-set|src)\(/i;

const targets = (value: string): Array<string> => [
  ...[...value.matchAll(urls)].map((match) => match[1] ?? match[2] ?? match[3] ?? ""),
  ...(urlStrings.test(value)
    ? [...value.matchAll(strings)].map((match) => match[1] ?? match[2] ?? "")
    : []),
];

const worst = (verdicts: ReadonlyArray<Verdict>): Verdict =>
  verdicts.includes("drop") ? "drop" : verdicts.includes("hold") ? "hold" : "load";

const widths = ["width", "inline-size"];
const widthLimits = new Set(["min-width", "max-width", "min-inline-size", "max-inline-size"]);

/** A number with a unit other than `%`, which may not fit the message. */
const unitLength = /\d[a-z]/i;

const customName = (name: string, scope: string) => {
  const prefix = scope === "" ? "custom-" : `custom-${scope}-`;
  return name.startsWith(prefix) ? name : `${prefix}${name.replace(/^custom-/, "")}`;
};

const animationNames = (value: string, scope: string) =>
  value
    .split(",")
    .map((name) => name.trim())
    .map((name) => (name === "none" ? name : customName(name, scope)))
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
const tidy = (style: CSSStyleDeclaration, policy: MediaPolicy, scope: string): boolean => {
  let held = false;
  for (const name of Array.from(style)) {
    const value = style.getPropertyValue(name);
    const priority = style.getPropertyPriority(name);
    const verdict = worst(targets(value).map((src) => judge(src, policy)));
    if (verdict !== "load") {
      style.removeProperty(name);
      held ||= verdict === "hold";
    } else if (widthLimits.has(name) && unitLength.test(value)) {
      style.setProperty(name, `min(${value}, 100%)`, priority);
    } else if (name === "animation-name") {
      style.setProperty(name, animationNames(value, scope), priority);
    }
  }
  fit(style);
  theme(style);
  return held;
};

const selectorParts = /("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')|([.#])(-?[_a-zA-Z][\w-]*)/g;

/** Renames each class and id selector to match the sanitized DOM attributes. */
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
  const held = tidy(rule.style, policy, scope);
  return ("cssRules" in rule && tidyRules(rule as Rules, policy, scope)) || held;
};

const tidyKeyframes = (rule: CSSKeyframesRule, policy: MediaPolicy, scope: string): boolean => {
  rule.name = customName(rule.name, scope);
  return [...rule.cssRules]
    .map((frame) => frame instanceof CSSKeyframeRule && tidy(frame.style, policy, scope))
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
  if (rule instanceof CSSKeyframesRule) return tidyKeyframes(rule, policy, scope);
  if (rule instanceof CSSConditionRule) return tidyRules(rule, policy, scope);
  if (nested(rule)) return tidy(rule.style, policy, scope);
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
 * A message's style sheet, scoped strictly to that message when `scope` is
 * given (`.prose-chat[data-prose-scope="<scope>"]`), or to `.prose-chat` when
 * omitted. `@scope` keeps every selector inside its root; keyframes stay
 * outside under scoped `custom-` names.
 */
const scopeSheet = (css: string, policy: MediaPolicy, scope: string) => {
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(css);
  const held = tidyRules(sheet, policy, scope);
  const rules = [...sheet.cssRules];
  const keyframes = rules.filter((rule) => rule instanceof CSSKeyframesRule);
  const scoped = rules.filter((rule) => !(rule instanceof CSSKeyframesRule));
  const root = scope === "" ? ".prose-chat" : `.prose-chat[data-prose-scope="${scope}"]`;
  const text = [
    ...keyframes.map((rule) => rule.cssText),
    ...(scoped.length > 0
      ? [`@scope (${root}) {\n${scoped.map((rule) => rule.cssText).join("\n")}\n}`]
      : []),
  ].join("\n");
  return { css: text, held };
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
  let held = false;
  for (const element of fragment.querySelectorAll<HTMLElement>("[style]")) {
    held = tidy(element.style, policy, scope) || held;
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
