import { markdownInline } from "../Prose.ts";

const bullet = /^[ \t]*(?:[-*+•]|\d{1,3}[.)])[ \t]+/;
const stat = /^([^:|]{1,30}):[ \t]*(.+)$/;
const thought = /^(\*\*.+?)[ \t]+[—–]{1,2}[ \t]+(.+)$/;
const labelled = /^\[(?:[A-Z][A-Z ]*:[ \t]*)?([^\]]+)\][ \t]*(.*)$/;

const trendOf = (value: string) =>
  /^[+]\s*[1-9]/.test(value) ? "up" : /^[-−]\s*[1-9]/.test(value) ? "down" : "even";

const chip = (kind: string, inner: string) =>
  `<span class="tracker-chip tracker-${kind}">${inner}</span>`;

/** `**A** ↔ **B** | BOND: +6 | Sparks: 0`: who, then each number as a chip coloured by its sign. */
const statRow = (text: string) => {
  const [head = "", ...rest] = text.split(/[ \t]+\|[ \t]+/);
  const stats = rest.map((part) => stat.exec(part.trim()));
  if (rest.length === 0 || stats.some((found) => found === null)) return undefined;
  const chips = stats.map((found) => {
    const [, key = "", value = ""] = found ?? [];
    return chip(trendOf(value), `${markdownInline(key.trim())} <b>${markdownInline(value)}</b>`);
  });
  return `<div class="tracker-row"><div class="tracker-head">${markdownInline(head)}</div><div class="tracker-chips">${chips.join("")}</div></div>`;
};

/** `**Name** — *what they think*`: the name over the thought, set as a quote. */
const thoughtRow = (text: string) => {
  const found = thought.exec(text);
  if (found === null) return undefined;
  const [, head = "", body = ""] = found;
  return `<div class="tracker-thought"><div class="tracker-head">${markdownInline(head)}</div><div class="tracker-quote">${markdownInline(body)}</div></div>`;
};

interface Detail {
  readonly badges: ReadonlyArray<string>;
  readonly note?: string;
}

/** What each piece after a labelled entry adds: badges, or words to its note. */
const pieces: ReadonlyArray<readonly [RegExp, (inner: string) => Detail]> = [
  [
    /^\(([^)]*)\)/,
    (inner) =>
      inner.includes(":")
        ? {
            badges: inner
              .split(/,[ \t]*(?=[^,:]{1,30}:)/)
              .map((pair) => chip("meta", markdownInline(pair.trim()))),
          }
        : { badges: [], note: inner },
  ],
  [
    /^\[([^\]]+)\]/,
    (inner) => ({
      badges: [chip(/secret|hidden/i.test(inner) ? "secret" : "meta", markdownInline(inner))],
    }),
  ],
  [/^\*\*([^*]+)\*\*/, (inner) => ({ badges: [chip("status", markdownInline(inner))] })],
  [/^[—–-]+()/, () => ({ badges: [] })],
];

const badgesOf = (rest: string) => {
  const badges: Array<string> = [];
  const notes: Array<string> = [];
  let left = rest.trim();
  while (left !== "") {
    const match = pieces
      .map(([pattern, read]) => [pattern.exec(left), read] as const)
      .find(([found]) => found !== null);
    if (match === undefined) {
      notes.push(left);
      break;
    }
    const [found, read] = match;
    const detail = read(found?.[1] ?? "");
    badges.push(...detail.badges);
    if (detail.note !== undefined) notes.push(detail.note);
    left = left.slice(found?.[0].length ?? left.length).trim();
  }
  return { badges, note: notes.join(" ") };
};

/** `[BULLET: Ryan's slip] (weight: 2, age: 1/12) [secret]`: what it is, then its details as badges. */
const labelledRow = (text: string) => {
  const found = labelled.exec(text);
  if (found === null) return undefined;
  const [, title = "", rest = ""] = found;
  const { badges, note } = badgesOf(rest);
  const said = note === "" ? "" : `<div class="tracker-note">${markdownInline(note)}</div>`;
  return `<div class="tracker-item"><div class="tracker-head">${markdownInline(title)}</div>${said}<div class="tracker-chips">${badges.join("")}</div></div>`;
};

const row = (text: string) =>
  statRow(text) ??
  thoughtRow(text) ??
  labelledRow(text) ??
  `<div class="tracker-line">${markdownInline(text)}</div>`;

/**
 * One tracker section's lines as rows the theme can lay out: numbers as
 * chips, thoughts as quotes, a labelled entry with its details as badges, and
 * any other line as written. A line indented under an item continues it.
 */
export const trackerRows = (lines: ReadonlyArray<string>) => {
  const items: Array<string> = [];
  for (const line of lines) {
    if (bullet.test(line) || items.length === 0) items.push(line.replace(bullet, "").trim());
    else items[items.length - 1] = `${items.at(-1)} ${line.trim()}`;
  }
  return `<div class="tracker-rows">${items.map(row).join("")}</div>`;
};
