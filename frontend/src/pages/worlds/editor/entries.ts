import type { Schema } from "effect";

/** A lorebook file: `entries` keyed by uid, and every other key it holds. */
export type World = { readonly [key: string]: Schema.Json };

/** One entry of a lorebook, with every key SillyTavern or another tool wrote. */
export type Entry = { readonly [key: string]: Schema.Json };

/** Where SillyTavern puts an entry's content, by its `position` number. */
export const positions: ReadonlyArray<{ readonly value: number; readonly label: string }> = [
  { value: 0, label: "Before character" },
  { value: 1, label: "After character" },
  { value: 5, label: "Before examples" },
  { value: 6, label: "After examples" },
  { value: 2, label: "Before author's note" },
  { value: 3, label: "After author's note" },
  { value: 4, label: "At depth" },
  { value: 7, label: "Outlet" },
];

/** Whose turn an entry at a depth is injected as, by `role`. */
export const roles: ReadonlyArray<{ readonly value: number; readonly label: string }> = [
  { value: 0, label: "System" },
  { value: 1, label: "User" },
  { value: 2, label: "Assistant" },
];

/** How secondary keys combine with the primary ones, by `selectiveLogic`. */
export const logics: ReadonlyArray<{ readonly value: number; readonly label: string }> = [
  { value: 0, label: "and any" },
  { value: 3, label: "and all" },
  { value: 2, label: "not any" },
  { value: 1, label: "not all" },
];

const isRecord = (value: unknown): value is { readonly [key: string]: Schema.Json } =>
  typeof value === "object" && value !== null && !Array.isArray(value);

const numericId = (id: string): number | null => {
  if (id.trim() === "") return null;
  const parsed = Number(id);
  return Number.isFinite(parsed) ? parsed : null;
};

/** A lorebook's entries, ordered as SillyTavern lists them: `displayIndex`, then uid. */
export const entriesOf = (world: World): ReadonlyArray<readonly [string, Entry]> => {
  const entries = isRecord(world.entries) ? world.entries : {};
  const order = (entry: Schema.Json) =>
    isRecord(entry) && typeof entry.displayIndex === "number" ? entry.displayIndex : 0;
  return Object.entries(entries)
    .filter((pair): pair is [string, Entry] => isRecord(pair[1]))
    .sort(([a, x], [b, y]) => {
      const byIndex = order(x) - order(y);
      if (byIndex !== 0) return byIndex;
      const na = numericId(a);
      const nb = numericId(b);
      if (na !== null && nb !== null) return na - nb;
      return a.localeCompare(b);
    });
};

/** A field's text, or empty. */
export const text = (entry: Entry, key: string): string => {
  const value = entry[key];
  return typeof value === "string" ? value : "";
};

/** A field's number, or `fallback`. */
export const number = (entry: Entry, key: string, fallback: number): number => {
  const value = entry[key];
  return typeof value === "number" ? value : fallback;
};

/** A field's list of keys, or none. */
export const keys = (entry: Entry, key: string): ReadonlyArray<string> => {
  const value = entry[key];
  return Array.isArray(value)
    ? value.filter((item): item is string => typeof item === "string")
    : [];
};

/** The lorebook with one entry's field set, every other key kept. */
export const withField = (world: World, uid: string, key: string, value: Schema.Json): World => {
  const entries = isRecord(world.entries) ? world.entries : {};
  const entry = isRecord(entries[uid]) ? entries[uid] : {};
  return { ...world, entries: { ...entries, [uid]: { ...entry, [key]: value } } };
};

/** The lorebook without one entry. */
export const withoutEntry = (world: World, uid: string): World => {
  const entries = isRecord(world.entries) ? { ...world.entries } : {};
  delete entries[uid];
  return { ...world, entries };
};

/** The fields SillyTavern gives a new entry (`newWorldInfoEntryTemplate`). */
const template = {
  key: [],
  keysecondary: [],
  comment: "",
  content: "",
  constant: false,
  vectorized: false,
  selective: true,
  selectiveLogic: 0,
  addMemo: true,
  order: 100,
  position: 0,
  disable: false,
  ignoreBudget: false,
  excludeRecursion: false,
  preventRecursion: false,
  delayUntilRecursion: false,
  probability: 100,
  useProbability: true,
  depth: 4,
  outletName: "",
  group: "",
  groupOverride: false,
  groupWeight: 100,
  scanDepth: null,
  caseSensitive: null,
  matchWholeWords: null,
  useGroupScoring: null,
  automationId: "",
  role: 0,
  sticky: null,
  cooldown: null,
  delay: null,
  triggers: [],
} satisfies Entry;

/** The lorebook with a new, empty entry at its end, and that entry's uid. */
export const withNewEntry = (world: World): readonly [World, string] => {
  const present = entriesOf(world);
  const uid = present.reduce((top, [id, entry]) => {
    const fromKey = numericId(id);
    const fromEntry =
      typeof entry.uid === "number" && Number.isFinite(entry.uid) ? entry.uid : null;
    const candidate = fromKey ?? fromEntry;
    return candidate === null ? top : Math.max(top, candidate + 1);
  }, 0);
  const entry = { ...template, uid, displayIndex: present.length };
  const entries = isRecord(world.entries) ? world.entries : {};
  return [{ ...world, entries: { ...entries, [String(uid)]: entry } }, String(uid)];
};

const RESERVED_NAMES = /^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/i;

/**
 * The name the server files a lorebook under, as `safe_name` in
 * `src/store/data_dir` makes it: without the characters a file name cannot
 * hold, and without dots or spaces at its end.
 */
export const storedName = (name: string): string =>
  [...name]
    .filter((letter) => !'/?<>\\:*|"'.includes(letter))
    .filter((letter) => {
      const code = letter.charCodeAt(0);
      return code > 0x1f && (code < 0x80 || code > 0x9f);
    })
    .join("")
    .replace(/[. ]+$/, "");

/** Whether `name` produces a valid, non-reserved file name on disk. */
export const validWorldName = (name: string): boolean => {
  const stored = storedName(name);
  return stored !== "" && !RESERVED_NAMES.test(stored);
};

/** Whether a new lorebook called `name` would land on the file of one in `names`. */
export const nameTaken = (name: string, names: ReadonlyArray<string>): boolean => {
  const stored = storedName(name).toLowerCase();
  return names.some((other) => storedName(other).toLowerCase() === stored);
};

/** Whether an entry's title, content or keys hold `needle`, which is in lower case. */
export const matchesFilter = (entry: Entry, needle: string): boolean => {
  if (needle === "") return true;
  return (
    text(entry, "comment").toLowerCase().includes(needle) ||
    text(entry, "content").toLowerCase().includes(needle) ||
    keys(entry, "key").some((key) => key.toLowerCase().includes(needle)) ||
    keys(entry, "keysecondary").some((key) => key.toLowerCase().includes(needle))
  );
};

/** Splits a comma-separated keyword box into non-empty trimmed keys. */
export const splitKeys = (value: string): ReadonlyArray<string> =>
  value
    .split(",")
    .map((key) => key.trim())
    .filter((key) => key !== "");
