import { markdownInline } from "../Prose.ts";
import { trackerRows } from "./rows.ts";

const rule = /^ {0,3}(?:(?:-[ \t]*){3,}|(?:\*[ \t]*){3,}|(?:_[ \t]*){3,})$/;
const blank = /^[ \t]*$/;
const heading =
  /^ {0,3}(?:#{1,6}[ \t]+)?\*\*([^*\n]{1,60})\*\*:?[ \t]*$|^ {0,3}#{1,6}[ \t]+([^\n]{1,60}?)[ \t#]*$/;
const item = /^[ \t]*(?:[-*+•]|\d{1,3}[.)])[ \t]+\S/;
const keyValue = /^[ \t]*(?:\*\*)?[A-Za-z][^:\n]{0,28}(?:\*\*)?:[ \t]+\S/;
const indented = /^(?: {2,}|\t)\S/;

interface Section {
  readonly title: string;
  readonly body: ReadonlyArray<string>;
}

const titleOf = (line: string) => {
  const found = heading.exec(line);
  return found === null ? undefined : (found[1] ?? found[2] ?? "").trim();
};

const isBodyLine = (line: string) => item.test(line) || keyValue.test(line) || indented.test(line);

/**
 * The sections a run of lines holds when every one of them is a heading line
 * with list or key-value items under it, or nothing when any line is something
 * else.
 */
const sectionsOf = (lines: ReadonlyArray<string>): ReadonlyArray<Section> | undefined => {
  const sections: Array<{ title: string; body: Array<string> }> = [];
  for (const line of lines) {
    if (blank.test(line)) continue;
    const title = titleOf(line);
    const open = sections.at(-1);
    if (title !== undefined) sections.push({ title, body: [] });
    else if (open !== undefined && isBodyLine(line)) open.body.push(line);
    else return undefined;
  }
  return sections.every((section) => section.body.length > 0) ? sections : undefined;
};

const drawn = (sections: ReadonlyArray<Section>, updating: boolean) =>
  [
    "<internal_states>",
    "<details>",
    `<summary>Internal states <span class="tracker-count">${sections.length}</span>${updating ? ' <span class="tracker-updating">updating…</span>' : ""}</summary>`,
    ...sections.map(
      ({ title, body }) =>
        `<details><summary>${markdownInline(title)}</summary>${trackerRows(body)}</details>`,
    ),
    "</details>",
    "</internal_states>",
  ].join("\n");

/**
 * A reply's trackers written as plain Markdown, such as a `---` and then
 * `**BONDS**`, `**CHEKHOV GUN**` and `**NPC THOUGHTS**` each over a list, drawn
 * as the folded `<internal_states>` block the same preset asks the model for,
 * so a display script that styles that block styles these too. Only the end of
 * the text is read: two or more such sections after the last thematic break,
 * or after the story's last paragraph, and nothing but them. A text that
 * already holds `<internal_states>` or a `<details>` is left as it is.
 * While `streaming`, arriving trailing heading/bullet fragments stay tucked
 * inside the folded indicator instead of flickering raw text below the block.
 */
export const foldTrackers = (text: string, streaming = false): string => {
  const key = `${streaming ? "1" : "0"}:${text}`;
  const known = folded.get(key);
  if (known !== undefined) return known;
  const fresh = foldAnew(text, streaming);
  folded.set(key, fresh);
  if (folded.size > KEPT) folded.delete(folded.keys().next().value ?? key);
  return fresh;
};

/** As many texts as `render` keeps rendered, for the same reason: every view of the chat folds each message again. */
const KEPT = 1000;
const folded = new Map<string, string>();

/**
 * A last line that may still be arriving as a reply streams in: a heading
 * whose words or closing `**` are still to come, or a bullet with no text
 * yet. A finished line of story, such as `**She smiled.** Then she left.`, is
 * none of these.
 */
const arriving =
  /^ {0,3}(?:#{1,6}(?:[ \t].*)?|\*\*[^*]*(?:\*\*:?[ \t]*)?|(?:[-*+•]|\d{1,3}[.)]?)[ \t]*)$/;

/**
 * The sections the text ends in, holding back the lines still arriving: at
 * most a heading and the first bullet under it, as `**NPC THOUGHTS**\n-`.
 */
const settling = (lines: ReadonlyArray<string>, end: number, held = 0): Settled | undefined => {
  const found = trailing(lines, end);
  if (found !== undefined || held === 2 || !arriving.test(lines[end - 1] ?? "")) {
    return found === undefined ? undefined : { ...found, end };
  }
  return settling(lines, storyEnd(lines, end - 1), held + 1);
};

interface Settled {
  readonly sections: ReadonlyArray<Section>;
  readonly start: number;
  readonly end: number;
}

const foldAnew = (text: string, streaming: boolean): string => {
  if (/<internal_states\b|<details\b/i.test(text)) return text;
  const lines = text.split("\n");
  const whole = storyEnd(lines, lines.length);
  const found = settling(lines, whole);
  if (found === undefined || found.sections.length < 2) return text;
  const before = breakBefore(lines, found.start);
  const hasTail = found.end !== whole;
  const tail = hasTail && !streaming ? ["", ...lines.slice(found.end, whole)] : [];
  return [...lines.slice(0, before), "", drawn(found.sections, streaming && hasTail), ...tail]
    .join("\n")
    .replace(/^\n+/, "");
};

const spare = (line: string | undefined) =>
  line !== undefined && (blank.test(line) || rule.test(line));

/** Where the text ends once the blank lines and breaks after its last words are left off. */
const storyEnd = (lines: ReadonlyArray<string>, end: number): number =>
  end > 0 && spare(lines[end - 1]) ? storyEnd(lines, end - 1) : end;

/** The longest run of sections that ends at `end`, going no further back than a break. */
const trailing = (lines: ReadonlyArray<string>, end: number) => {
  let found: { readonly sections: ReadonlyArray<Section>; readonly start: number } | undefined;
  for (let at = end - 1; at >= 0; at--) {
    const line = lines[at] ?? "";
    if (rule.test(line)) break;
    if (titleOf(line) === undefined) continue;
    const sections = sectionsOf(lines.slice(at, end));
    if (sections === undefined) break;
    found = { sections, start: at };
  }
  return found;
};

const openDetailsTag = /<details\b([^>]*?)\s+open(?:=(?:"[^"]*"|'[^']*'|[^\s>]*))?([^>]*)>/gi;
const internalStatesBlock =
  /(?:<!--\s*GFX_START\s*-->\s*)?<internal_states\b[^>]*>[\s\S]*?(?:<\/internal_states\s*>|$)(?:\s*<!--\s*GFX_END\s*-->)?/gi;

/** Ensures `<details>` inside `<internal_states>` start closed even when a model or preset sets `open`. */
export const collapseInternalStateMarkup = (text: string): string =>
  text.replace(internalStatesBlock, (block) => block.replace(openDetailsTag, "<details$1$2>"));

/** Strips `<internal_states>` blocks (including folded trackers) when the user hides internal states. */
export const stripInternalStates = (text: string): string =>
  text
    .replace(internalStatesBlock, "")
    .replace(/\n[ \t]*(?:(?:-[ \t]*){3,}|(?:\*[ \t]*){3,}|(?:_[ \t]*){3,})[ \t]*$/, "")
    .trimEnd();

/** Where the story ends before `start`: past its blank lines and the one break that opened the trackers. */
const breakBefore = (lines: ReadonlyArray<string>, start: number) => {
  let before = start;
  while (before > 0 && blank.test(lines[before - 1] ?? "")) before--;
  return before > 0 && rule.test(lines[before - 1] ?? "") ? before - 1 : before;
};
