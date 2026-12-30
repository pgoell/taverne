const rule = /^ {0,3}(?:(?:-[ \t]*){3,}|(?:\*[ \t]*){3,}|(?:_[ \t]*){3,})$/;
const blank = /^[ \t]*$/;
const heading =
  /^ {0,3}(?:#{1,6}[ \t]+)?\*\*([^*\n]{1,60})\*\*:?[ \t]*$|^ {0,3}#{1,6}[ \t]+([^\n]{1,60}?)[ \t#]*$/;
const item = /^[ \t]*(?:[-*+•]|\d{1,3}[.)])[ \t]+\S/;
const keyValue = /^[ \t]*(?:\*\*)?[A-Za-z][^:\n]{0,28}(?:\*\*)?:[ \t]+\S/;
const indented = /^(?: {2,}|\t)\S/;

/** One Markdown tracker section (heading plus its list/key-value lines). */
export interface TrackerSection {
  readonly title: string;
  readonly body: ReadonlyArray<string>;
}

/** A trailing run of Markdown tracker sections detected at the end of a reply. */
export interface TrackerBlock {
  readonly lines: ReadonlyArray<string>;
  readonly whole: number;
  readonly before: number;
  readonly start: number;
  readonly end: number;
  readonly sections: ReadonlyArray<TrackerSection>;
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
const sectionsOf = (lines: ReadonlyArray<string>): ReadonlyArray<TrackerSection> | undefined => {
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

const spare = (line: string | undefined) =>
  line !== undefined && (blank.test(line) || rule.test(line));

/** Where the text ends once the blank lines and breaks after its last words are left off. */
const storyEnd = (lines: ReadonlyArray<string>, end: number): number =>
  end > 0 && spare(lines[end - 1]) ? storyEnd(lines, end - 1) : end;

/** The longest run of sections that ends at `end`, going no further back than a break. */
const trailing = (lines: ReadonlyArray<string>, end: number) => {
  let found:
    | { readonly sections: ReadonlyArray<TrackerSection>; readonly start: number }
    | undefined;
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
const settling = (
  lines: ReadonlyArray<string>,
  end: number,
  held = 0,
):
  | {
      readonly sections: ReadonlyArray<TrackerSection>;
      readonly start: number;
      readonly end: number;
    }
  | undefined => {
  const found = trailing(lines, end);
  if (found !== undefined || held === 2 || !arriving.test(lines[end - 1] ?? "")) {
    return found === undefined ? undefined : { ...found, end };
  }
  return settling(lines, storyEnd(lines, end - 1), held + 1);
};

/** Where the story ends before `start`: past its blank lines and the one break that opened the trackers. */
const breakBefore = (lines: ReadonlyArray<string>, start: number) => {
  let before = start;
  while (before > 0 && blank.test(lines[before - 1] ?? "")) before--;
  return before > 0 && rule.test(lines[before - 1] ?? "") ? before - 1 : before;
};

/**
 * Finds two or more plain-Markdown tracker sections at the end of `text`
 * (optionally allowing an in-progress trailing heading or bullet while
 * streaming). Returns `undefined` when `<internal_states>` / `<details>` are
 * already present or non-tracker prose follows.
 */
export const findTrackerBlock = (text: string): TrackerBlock | undefined => {
  if (/<internal_states\b|<details\b/i.test(text)) return undefined;
  const lines = text.split("\n");
  const whole = storyEnd(lines, lines.length);
  const found = settling(lines, whole);
  if (found === undefined || found.sections.length < 2) return undefined;
  return {
    lines,
    whole,
    before: breakBefore(lines, found.start),
    start: found.start,
    end: found.end,
    sections: found.sections,
  };
};

/** Character offset in `text` where a trailing Markdown tracker block starts, or undefined if none. */
export const trackerStartOffset = (text: string): number | undefined => {
  const block = findTrackerBlock(text);
  if (block === undefined) return undefined;
  let offset = 0;
  for (let i = 0; i < block.before; i++) {
    offset += (block.lines[i]?.length ?? 0) + 1;
  }
  return block.before === 0 ? 0 : offset - 1;
};

/** Removes a trailing blank-line / thematic-break tail left behind after stripping trackers. */
export const trimTrailingRule = (text: string): string => {
  const lines = text.split("\n");
  const end = storyEnd(lines, lines.length);
  return lines.slice(0, end).join("\n").trimEnd();
};
