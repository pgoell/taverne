import { Predicate } from "effect";

const BACKGROUNDS = "/api/backgrounds";

/**
 * `chat_metadata.custom_background`, the `BG_METADATA_KEY` of SillyTavern's
 * `public/scripts/backgrounds.js`
 * (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/backgrounds.js#L14>).
 */
const BACKGROUND = "custom_background";

const unwrapped = (value: string): string => {
  const url = /^\s*url\(\s*(.*?)\s*\)\s*$/.exec(value);
  const inside = (url?.[1] ?? value).trim();
  const quote = /^(["'])(.*)\1$/.exec(inside);
  return (quote?.[2] ?? inside).trim();
};

const decoded = (text: string): string => {
  try {
    return decodeURIComponent(text);
  } catch {
    return text;
  }
};

/**
 * The background a chat is locked to, read from the chat's header line, or
 * nothing when the chat is shown on whatever background the app draws.
 *
 * The value is a CSS `url()` of a file under `backgrounds/`, as SillyTavern
 * and taverne's `lockChatBackground` write it, so the file name is what
 * follows the last `/`, still percent-encoded.
 */
export const lockedBackground = (header: unknown): string | undefined => {
  const metadata = Predicate.hasProperty(header, "chat_metadata")
    ? header.chat_metadata
    : undefined;
  const value = Predicate.hasProperty(metadata, BACKGROUND) ? metadata[BACKGROUND] : undefined;
  if (!Predicate.isString(value)) return undefined;
  const path = unwrapped(value);
  const name = decoded(path.slice(path.lastIndexOf("/") + 1));
  return name === "" ? undefined : name;
};

/** The URL of a background in full size. */
export const backgroundUrl = (name: string): string => `${BACKGROUNDS}/${encodeURIComponent(name)}`;

/** The URL of a background's thumbnail, as many pixels as 160 by 90. */
export const thumbnailUrl = (name: string): string => `${backgroundUrl(name)}/thumbnail`;

/** The forms `exportChat` writes a chat in. */
export type Form = "txt" | "jsonl";

/** The URL that downloads a chat as a file of `form`. */
export const exportUrl = (card: string, chat: string, form: Form): string =>
  `/api/characters/${encodeURIComponent(card)}/chats/${encodeURIComponent(chat)}/export?format=${form}`;
