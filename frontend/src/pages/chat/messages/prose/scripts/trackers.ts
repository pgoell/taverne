import { markdownLine } from "../Prose.ts";

const rule = /^ {0,3}(?:(?:-[ \t]*){3,}|(?:\*[ \t]*){3,}|(?:_[ \t]*){3,})$/;
const blank = /^[ \t]*$/;
const heading =
  /^ {0,3}(?:#{1,6}[ \t]+)?\*\*([^*\n]{1,60})\*\*:?[ \t]*$|^ {0,3}#{1,6}[ \t]+([^\n]{1,60}?)[ \t#]*$/;
const item = /^[ \t]*(?:[-*+•]|\d{1,3}[.)])[ \t]+\S/;
const indented = /^(?: {2,}|\t)\S/;

interface Section {
  readonly title: string;
  readonly body: ReadonlyArray<string>;
}

const titleOf = (line: string) => {
  const found = heading.exec(line);
  return found === null ? undefined : (found[1] ?? found[2] ?? "").trim();
};

/**
 * The sections a run of lines holds when every one of them is a heading line
 * with a list under it, or nothing when any line is something else.
 */
const sectionsOf = (lines: ReadonlyArray<string>): ReadonlyArray<Section> | undefined => {
  const sections: Array<{ title: string; body: Array<string> }> = [];
  for (const line of lines) {
    if (blank.test(line)) continue;
    const title = titleOf(line);
    const open = sections.at(-1);
    if (title !== undefined) sections.push({ title, body: [] });
    else if (open !== undefined && (item.test(line) || indented.test(line))) open.body.push(line);
    else return undefined;
  }
  return sections.every((section) => section.body.length > 0) ? sections : undefined;
};

const drawn = (sections: ReadonlyArray<Section>) =>
  [
    "<internal_states>",
    "<details>",
    "<summary>Internal states</summary>",
    ...sections.map(
      ({ title, body }) =>
        `<details><summary>${markdownLine(title)
          .replace(/^<p>|<\/p>$/g, "")
          .trim()}</summary>${markdownLine(body.join("\n"))}</details>`,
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
 */
export const foldTrackers = (text: string): string => {
  if (/<internal_states\b|<details\b/i.test(text)) return text;
  const lines = text.split("\n");
  const end = storyEnd(lines, lines.length);
  const found = trailing(lines, end);
  if (found === undefined || found.sections.length < 2) return text;
  const before = breakBefore(lines, found.start);
  return [...lines.slice(0, before), "", drawn(found.sections)].join("\n").replace(/^\n+/, "");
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

/** Where the story ends before `start`: past its blank lines and the one break that opened the trackers. */
const breakBefore = (lines: ReadonlyArray<string>, start: number) => {
  let before = start;
  while (before > 0 && blank.test(lines[before - 1] ?? "")) before--;
  return before > 0 && rule.test(lines[before - 1] ?? "") ? before - 1 : before;
};
