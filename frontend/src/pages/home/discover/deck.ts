import type { Characters_Entry, Chats_RecentChat } from "../../../api/generated.ts";
import type { CardData } from "../../../queries/characters/ReadCard.ts";

/** Filter mode for which characters enter the swipe deck. */
export type DeckFilter = "all" | "unchatted" | "favourites";

/** Gesture decision once a drag crosses a swipe threshold. */
export type SwipeOutcome = "pass" | "chat" | "fav" | null;

/** Structured text fields extracted from a character card's V2 `data`. */
export interface CardDetails {
  readonly description: string;
  readonly personality: string;
  readonly scenario: string;
  readonly firstMes: string;
  readonly creatorNotes: string;
  readonly creator: string;
  readonly version: string;
}

const mulberry32 = (seed: number): (() => number) => {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let mixed = Math.imul(state ^ (state >>> 15), 1 | state);
    mixed = (mixed + Math.imul(mixed ^ (mixed >>> 7), 61 | mixed)) ^ mixed;
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4294967296;
  };
};

/** Returns a deterministic shuffled deck of character stems for `filter` and `seed`. */
export const buildDeck = (
  characters: ReadonlyArray<Characters_Entry>,
  recent: ReadonlyArray<Chats_RecentChat>,
  filter: DeckFilter,
  seed: number,
  excluded: ReadonlySet<string> = new Set(),
): ReadonlyArray<Characters_Entry> => {
  const chatted = new Set(recent.map((chat) => chat.card));
  const pool = characters.filter((character) => {
    if (excluded.has(character.stem)) return false;
    if (filter === "unchatted") return !chatted.has(character.stem);
    if (filter === "favourites") return character.fav;
    return true;
  });
  const ordered = [...pool].sort((a, b) => a.stem.localeCompare(b.stem));
  const next = mulberry32(seed);
  for (let index = ordered.length - 1; index > 0; index -= 1) {
    const swap = Math.floor(next() * (index + 1));
    const current = ordered[index];
    const target = ordered[swap];
    if (current !== undefined && target !== undefined) {
      ordered[index] = target;
      ordered[swap] = current;
    }
  }
  return ordered;
};

/** Classifies a pointer drag delta into pass (left), chat (right), favourite (up), or none. */
export const classifySwipe = (
  dx: number,
  dy: number,
  allowUp: boolean,
  threshold = 90,
): SwipeOutcome => {
  const absX = Math.abs(dx);
  const absY = Math.abs(dy);
  if (absX >= threshold && absX >= absY * 1.15) {
    return dx < 0 ? "pass" : "chat";
  }
  if (allowUp && dy <= -threshold && absY >= absX * 1.2) {
    return "fav";
  }
  return null;
};

/** Computes the active preview badge and normalized intensity (0..1) while dragging. */
export const dragPreview = (
  dx: number,
  dy: number,
  allowUp: boolean,
  threshold = 90,
): { readonly outcome: SwipeOutcome; readonly strength: number } => {
  const absX = Math.abs(dx);
  const absY = Math.abs(dy);
  if (absX > 18 && absX >= absY * 1.1) {
    return {
      outcome: dx < 0 ? "pass" : "chat",
      strength: Math.min(1, absX / threshold),
    };
  }
  if (allowUp && dy < -18 && absY >= absX * 1.1) {
    return {
      outcome: "fav",
      strength: Math.min(1, absY / threshold),
    };
  }
  return { outcome: null, strength: 0 };
};

const stringField = (data: CardData | undefined, key: string): string => {
  const value = data?.[key];
  return typeof value === "string" ? value.trim() : "";
};

/** Reads human-readable story and metadata fields out of V2 `CardData`. */
export const cardFields = (data: CardData | undefined): CardDetails => ({
  description: stringField(data, "description"),
  personality: stringField(data, "personality"),
  scenario: stringField(data, "scenario"),
  firstMes: stringField(data, "first_mes"),
  creatorNotes: stringField(data, "creator_notes"),
  creator: stringField(data, "creator"),
  version: stringField(data, "character_version"),
});

/** Removes a character from a list of passed stems so deleted cards cannot be undone back. */
export const withoutStem = (stems: ReadonlyArray<string>, stem: string): ReadonlyArray<string> =>
  stems.filter((item) => item !== stem);
