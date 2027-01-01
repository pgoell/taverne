import type { MediaPolicy } from "../../../../queries/settings/media/ReadExternalMedia.ts";

/** The tags whose `src` loads media, and the only tags that keep one. */
const media = "img, audio, video, source";

/** A player shows nothing of its own, so a note in its place stands for it. */
const players = new Set(["AUDIO", "VIDEO"]);

const inline = /^data:image[/]/i;

const parsed = (src: string): URL | undefined => {
  try {
    return new URL(src, window.location.href);
  } catch {
    return undefined;
  }
};

/**
 * Whether the browser may fetch `src` at all: a relative URL, `http`, `https`,
 * or a picture carried inline. `javascript:`, `data:text/html` and every other
 * scheme are refused whatever the policy says.
 */
const fetchable = (src: string): boolean => {
  if (inline.test(src)) return true;
  const url = parsed(src);
  return url !== undefined && (url.protocol === "http:" || url.protocol === "https:");
};

/**
 * Whether `src` names an origin other than the page's. A picture carried
 * inline names no origin and reaches out to none, so it counts as the page's
 * own, as SillyTavern's check also leaves it.
 *
 * The URL is parsed rather than matched, so `https://example.com@host/x`
 * cannot read as this origin.
 */
const external = (src: string): boolean => {
  if (inline.test(src)) return false;
  const url = parsed(src);
  return url === undefined || url.origin !== window.location.origin;
};

/** What becomes of one URL that a message would load. */
export type Verdict =
  /** It loads. */
  | "load"
  /** The policy keeps it out, and a note says so where it was. */
  | "hold"
  /** Nothing could load it, so it goes without a note: there is nothing to allow. */
  | "drop";

/** What becomes of `src` under `policy`. */
export const judge = (src: string, policy: MediaPolicy): Verdict => {
  if (!fetchable(src)) return "drop";
  return policy === "allowed" || !external(src) ? "load" : "hold";
};

const verdict = (element: Element, policy: MediaPolicy): Verdict => {
  const src = element.getAttribute("src");
  if (src === null || src === "") {
    return players.has(element.tagName) ? "load" : "drop";
  }
  return judge(src, policy);
};

/**
 * The element a note takes the place of. A `<source>` is no use without the
 * player around it, and a note left inside a player would never be shown,
 * because a player draws its children only where it cannot play at all.
 */
const shown = (element: Element): Element => {
  const parent = element.parentElement;
  return element.tagName === "SOURCE" && parent !== null && players.has(parent.tagName)
    ? parent
    : element;
};

/**
 * The note's own class. A message cannot write it: `keepMadeUpTags` renames
 * every class an author writes to `custom-<name>`, and the note is made here,
 * after that pass, so no message can claim media was held back when none was.
 */
const BLOCKED = "media-blocked";

const note = () => {
  const span = window.document.createElement("span");
  span.className = BLOCKED;
  span.textContent = "External media blocked";
  return span;
};

const stripNonAnchorHrefs = (fragment: DocumentFragment, policy: MediaPolicy): boolean => {
  let blocked = false;
  for (const element of fragment.querySelectorAll("[href]")) {
    if (element.localName === "a") continue;
    const href = element.getAttribute("href")?.trim() ?? "";
    if (href.startsWith("#")) continue;
    if (judge(href, policy) === "hold") blocked = true;
    element.removeAttribute("href");
  }
  return blocked;
};

/**
 * Puts a note where each piece of media the policy keeps out was, so that a
 * reader sees it was held back rather than that the message was short. A `src`
 * on any other tag goes, because the attribute list cannot name a tag.
 */
export const hold = (fragment: DocumentFragment, policy: MediaPolicy): boolean => {
  const held = new Set<Element>();
  const blockedHref = stripNonAnchorHrefs(fragment, policy);
  for (const element of fragment.querySelectorAll("[src]")) {
    if (!element.matches(media)) element.removeAttribute("src");
  }
  for (const element of fragment.querySelectorAll(media)) {
    switch (verdict(element, policy)) {
      case "hold":
        held.add(shown(element));
        break;
      case "drop":
        element.remove();
        break;
      case "load":
        break;
    }
  }
  for (const element of held) element.replaceWith(note());
  return held.size > 0 || blockedHref;
};
