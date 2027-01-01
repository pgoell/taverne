import type { Characters_Entry, Chats_RecentChat, Tags_Shown } from "../../api/generated.ts";
import { timeOf } from "../../components/ago/ago.ts";

/** Distinct recently chatted characters other than `skipCard`, resolved to display names. */
export const recentOthersOf = (
  recent: ReadonlyArray<Chats_RecentChat>,
  characters: ReadonlyArray<Characters_Entry>,
  skipCard: string | undefined,
  limit = 8,
): ReadonlyArray<{ readonly card: string; readonly name: string; readonly chat: string }> => {
  const names = new Map(characters.map((c) => [c.stem, c.name]));
  const seen = new Set<string>(skipCard === undefined ? [] : [skipCard]);
  const out: Array<{ readonly card: string; readonly name: string; readonly chat: string }> = [];
  for (const entry of recent) {
    if (seen.has(entry.card)) continue;
    seen.add(entry.card);
    out.push({ card: entry.card, name: names.get(entry.card) ?? entry.card, chat: entry.name });
    if (out.length >= limit) break;
  }
  return out;
};

/** One tag of the gallery, by name: its colours and the cards that carry it. */
export interface Chip {
  readonly name: string;
  readonly color: string;
  readonly text: string;
  readonly cards: ReadonlySet<string>;
}

/** How the home gallery orders character cards. */
export type SortOrder = "recent" | "name" | "modified" | "messages";

/** Available gallery sort options in menu order. */
export const SORT_OPTIONS: ReadonlyArray<{ readonly id: SortOrder; readonly label: string }> = [
  { id: "recent", label: "Recent" },
  { id: "name", label: "Name A–Z" },
  { id: "modified", label: "Recently modified" },
  { id: "messages", label: "Most messages" },
];

/** Aggregated chat activity for one character across the recent chats feed. */
export interface ChatStats {
  readonly time: number | null;
  readonly chat: string;
  readonly messages: number;
}

/** Active gallery filter and sort choices. */
export interface LibraryQuery {
  readonly query: string;
  readonly favourites: boolean;
  readonly tags: ReadonlyArray<string>;
  readonly sort: SortOrder;
}

/**
 * The gallery's tags: SillyTavern's tags and the cards' own, merged by name,
 * keeping only those a listed character carries.
 */
export const chipsOf = (
  characters: ReadonlyArray<Characters_Entry>,
  tags: ReadonlyArray<Tags_Shown>,
): ReadonlyArray<Chip> => {
  const chips = new Map<
    string,
    { name: string; color: string; text: string; cards: Set<string> }
  >();
  const chip = (name: string) => {
    const key = name.toLowerCase();
    const found = chips.get(key) ?? { name, color: "", text: "", cards: new Set<string>() };
    chips.set(key, found);
    return found;
  };
  for (const tag of tags) {
    if (tag.characters.length === 0) continue;
    const found = chip(tag.name);
    found.color ||= tag.color;
    found.text ||= tag.color2;
    for (const card of tag.characters) found.cards.add(card);
  }
  const known = new Set(characters.map(({ stem }) => stem));
  for (const character of characters)
    for (const name of character.tags)
      if (name.trim() !== "") chip(name.trim()).cards.add(character.stem);
  return [...chips.values()].filter((found) => [...found.cards].some((card) => known.has(card)));
};

const hiddenOnCards = (tags: ReadonlyArray<Tags_Shown>) =>
  new Set(tags.filter((tag) => tag.hidden_on_card).map((tag) => tag.name.toLowerCase()));

/** The tags a card shows on itself, leaving out those marked to stay off it. */
export const tagsOn = (
  stem: string,
  chips: ReadonlyArray<Chip>,
  tags: ReadonlyArray<Tags_Shown>,
) => {
  const hidden = hiddenOnCards(tags);
  return chips.filter((chip) => chip.cards.has(stem) && !hidden.has(chip.name.toLowerCase()));
};

/**
 * The tags each card shows on itself, by card stem, leaving out those marked
 * to stay off it; a card with none is missing.
 */
export const tagsByCard = (
  chips: ReadonlyArray<Chip>,
  tags: ReadonlyArray<Tags_Shown>,
): ReadonlyMap<string, ReadonlyArray<Chip>> => {
  const hidden = hiddenOnCards(tags);
  const byCard = new Map<string, Array<Chip>>();
  for (const chip of chips) {
    if (hidden.has(chip.name.toLowerCase())) continue;
    for (const card of chip.cards) {
      const shown = byCard.get(card) ?? [];
      shown.push(chip);
      byCard.set(card, shown);
    }
  }
  return byCard;
};

/** The colour dot of a tag's filter button. */
export const dotStyle = (chip: Chip) =>
  chip.color === "" ? {} : { "background-color": chip.color };

/** The colours of a tag chip, or none for the default look. */
export const chipStyle = (chip: Chip) => ({
  ...(chip.color === "" ? {} : { "background-color": chip.color }),
  ...(chip.text === "" ? {} : { color: chip.text }),
});

/** Aggregates newest chat timestamp, chat name, and total message count per character. */
export const chatStats = (
  chats: ReadonlyArray<Chats_RecentChat>,
): ReadonlyMap<string, ChatStats> => {
  const map = new Map<string, ChatStats>();
  for (const chat of chats) {
    const parsed = timeOf(chat.last_date);
    const time = Number.isNaN(parsed) ? null : parsed;
    const prev = map.get(chat.card);
    if (prev === undefined) {
      map.set(chat.card, { time, chat: chat.name, messages: chat.messages });
    } else {
      const newer = time !== null && (prev.time === null || time > prev.time);
      map.set(chat.card, {
        time: newer ? time : prev.time,
        chat: newer ? chat.name : prev.chat,
        messages: prev.messages + chat.messages,
      });
    }
  }
  return map;
};

/** Default number of tag chips shown before collapsing behind a "more" toggle. */
export const COLLAPSED_TAG_LIMIT = 8;

/** Ordered tag chips split into the collapsed preview and the remaining count. */
export interface ChipPartition {
  readonly ordered: ReadonlyArray<Chip>;
  readonly visible: ReadonlyArray<Chip>;
  readonly hiddenCount: number;
}

/**
 * Orders gallery tags by character count descending (then name), keeping any
 * active filter tags visible even when the tag bar is collapsed.
 */
export const partitionChips = (
  chips: ReadonlyArray<Chip>,
  selected: ReadonlyArray<string>,
  limit = COLLAPSED_TAG_LIMIT,
): ChipPartition => {
  const ordered = [...chips].sort(
    (a, b) =>
      b.cards.size - a.cards.size ||
      a.name.localeCompare(b.name, undefined, { sensitivity: "base" }),
  );
  const picked = ordered.filter((chip) => hasTag(selected, chip.name));
  const rest = ordered.filter((chip) => !hasTag(selected, chip.name));
  const slots = Math.max(0, limit - picked.length);
  const collapsed = [...picked, ...rest.slice(0, slots)];
  if (ordered.length <= collapsed.length + 1) {
    return { ordered, visible: ordered, hiddenCount: 0 };
  }
  return { ordered, visible: collapsed, hiddenCount: ordered.length - collapsed.length };
};

/** Checks whether `name` is currently active in the multi-tag filter list. */
export const hasTag = (selected: ReadonlyArray<string>, name: string): boolean => {
  const lower = name.toLowerCase();
  return selected.some((tag) => tag.toLowerCase() === lower);
};

/** Toggles `name` in or out of the active multi-tag filter list. */
export const toggleTag = (selected: ReadonlyArray<string>, name: string): ReadonlyArray<string> => {
  const lower = name.toLowerCase();
  return selected.some((tag) => tag.toLowerCase() === lower)
    ? selected.filter((tag) => tag.toLowerCase() !== lower)
    : [...selected, name];
};

const matchesQuery = (
  character: Characters_Entry,
  taggedMatches: ReadonlySet<string>,
  needle: string,
): boolean => {
  if (needle === "") return true;
  if (character.name.toLowerCase().includes(needle)) return true;
  if (character.stem.toLowerCase().includes(needle)) return true;
  if (character.tags.some((tag) => tag.toLowerCase().includes(needle))) return true;
  return taggedMatches.has(character.stem);
};

const compareBy = (
  sort: SortOrder,
  stats: ReadonlyMap<string, ChatStats>,
): ((a: Characters_Entry, b: Characters_Entry) => number) => {
  const byName = (a: Characters_Entry, b: Characters_Entry) =>
    a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
  const byRecent = (a: Characters_Entry, b: Characters_Entry) => {
    const at = stats.get(a.stem)?.time ?? null;
    const bt = stats.get(b.stem)?.time ?? null;
    if (at !== bt) {
      if (bt === null) return -1;
      if (at === null) return 1;
      return bt - at;
    }
    return b.modified - a.modified || byName(a, b);
  };
  if (sort === "name") return byName;
  if (sort === "modified") return (a, b) => b.modified - a.modified || byName(a, b);
  if (sort === "messages") {
    return (a, b) => {
      const diff = (stats.get(b.stem)?.messages ?? 0) - (stats.get(a.stem)?.messages ?? 0);
      return diff !== 0 ? diff : byRecent(a, b);
    };
  }
  return byRecent;
};

/** Filters characters by query, favourites, and multi-selected tags, then sorts them. */
export const filterAndSort = (
  characters: ReadonlyArray<Characters_Entry>,
  chips: ReadonlyArray<Chip>,
  stats: ReadonlyMap<string, ChatStats>,
  query: LibraryQuery,
): ReadonlyArray<Characters_Entry> => {
  const needle = query.query.trim().toLowerCase();
  const byName = new Map(chips.map((chip) => [chip.name.toLowerCase(), chip]));
  const required = query.tags
    .map((tag) => byName.get(tag.toLowerCase()))
    .filter((chip): chip is Chip => chip !== undefined);
  const taggedMatches = new Set(
    needle === ""
      ? []
      : chips
          .filter((chip) => chip.name.toLowerCase().includes(needle))
          .flatMap((chip) => [...chip.cards]),
  );
  const kept = characters.filter((character) => {
    if (query.favourites && !character.fav) return false;
    if (required.some((chip) => !chip.cards.has(character.stem))) return false;
    return matchesQuery(character, taggedMatches, needle);
  });
  return [...kept].sort(compareBy(query.sort, stats));
};

const CARD_EXTENSIONS = /\.(png|json|charx|byaf)$/i;
const JANITOR_HOST = /(?:^|\.)(?:janitorai|jannyai)\.com$/i;
const CHARACTER_UUID = /[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}/i;

/** Whether a dropped file has a supported character card extension. */
export const isCardFile = (file: Pick<File, "name">): boolean => CARD_EXTENSIONS.test(file.name);

/**
 * Detects a JanitorAI or JannyAI URL, which cannot be fetched server-side
 * because of Cloudflare, and returns a browser download page when a character
 * UUID is present.
 */
export const manualImportHint = (
  input: string,
): { readonly downloadPage: string | null } | null => {
  let parsed: URL;
  try {
    parsed = new URL(input.trim());
  } catch {
    return null;
  }
  if (parsed.protocol !== "https:" && parsed.protocol !== "http:") return null;
  if (!JANITOR_HOST.test(parsed.hostname)) return null;
  const match = CHARACTER_UUID.exec(parsed.pathname);
  return {
    downloadPage: match ? `https://jannyai.com/characters/${match[0].toLowerCase()}` : null,
  };
};
