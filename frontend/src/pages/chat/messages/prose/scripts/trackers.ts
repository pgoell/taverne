import { markdownInline } from "../Prose.ts";
import { trackerRows } from "./rows.ts";
import { findTrackerBlock, type TrackerSection, trimTrailingRule } from "./sections.ts";

const drawn = (sections: ReadonlyArray<TrackerSection>, updating: boolean) =>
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

const foldAnew = (text: string, streaming: boolean): string => {
  const block = findTrackerBlock(text);
  if (block === undefined) return text;
  const hasTail = block.end !== block.whole;
  const tail = hasTail && !streaming ? ["", ...block.lines.slice(block.end, block.whole)] : [];
  return [
    ...block.lines.slice(0, block.before),
    "",
    drawn(block.sections, streaming && hasTail),
    ...tail,
  ]
    .join("\n")
    .replace(/^\n+/, "");
};

const openDetailsTag = /<details\b([^>]*?)\s+open(?:=(?:"[^"]*"|'[^']*'|[^\s>]*))?([^>]*)>/gi;
const internalStatesBlock =
  /(?:<!--\s*GFX_START\s*-->\s*)?<internal_states\b[^>]*>[\s\S]*?(?:<\/internal_states\s*>|$)(?:\s*<!--\s*GFX_END\s*-->)?/gi;

/** Ensures `<details>` inside `<internal_states>` start closed even when a model or preset sets `open`. */
export const collapseInternalStateMarkup = (text: string): string =>
  text.replace(internalStatesBlock, (block) => block.replace(openDetailsTag, "<details$1$2>"));

/** Strips `<internal_states>` blocks (including folded trackers) when the user hides internal states. */
export const stripInternalStates = (text: string): string =>
  trimTrailingRule(text.replace(internalStatesBlock, ""));
