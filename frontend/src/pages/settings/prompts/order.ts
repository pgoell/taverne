import type { Preset } from "../../../queries/settings/presets/ReadPreset.ts";

/** One prompt of a chat completion preset, as the prompt manager shows it. */
export interface Prompt {
  readonly identifier: string;
  readonly name: string;
  readonly role: string;
  readonly content: string;
  readonly system_prompt: boolean;
  readonly marker: boolean;
  readonly injection_position: number;
  readonly injection_depth: number;
  readonly injection_order: number;
  readonly forbid_overrides: boolean;
}

/** A place in the order: the prompt it names, when the preset has one, and whether it is on. */
export interface Placed {
  readonly identifier: string;
  readonly enabled: boolean;
  readonly prompt: Prompt | undefined;
}

/**
 * SillyTavern's prompt manager reads the order kept for this character id
 * (`dummyId` in public/scripts/openai.js) and no other, as the server does.
 */
const ORDER_CHARACTER = 100001;

const record = (value: unknown): Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};

const text = (value: unknown, fallback = "") => (typeof value === "string" ? value : fallback);
const number = (value: unknown, fallback = 0) => (typeof value === "number" ? value : fallback);

const promptOf = (value: unknown): Prompt | undefined => {
  const fields = record(value);
  const identifier = text(fields.identifier);
  if (identifier === "") return undefined;
  return {
    identifier,
    name: text(fields.name, identifier),
    role: text(fields.role, "system"),
    content: text(fields.content),
    system_prompt: fields.system_prompt === true,
    marker: fields.marker === true,
    injection_position: number(fields.injection_position),
    injection_depth: number(fields.injection_depth, 4),
    injection_order: number(fields.injection_order, 100),
    forbid_overrides: fields.forbid_overrides === true,
  };
};

const list = (value: unknown): ReadonlyArray<unknown> => (Array.isArray(value) ? value : []);

const orderOf = (preset: Preset): ReadonlyArray<unknown> =>
  list(
    list(preset.prompt_order)
      .map(record)
      .find((order) => order.character_id === ORDER_CHARACTER)?.order,
  );

/**
 * Every prompt of the preset in the order the prompt manager keeps, then the
 * prompts that order leaves out, as off. A place whose prompt the preset
 * lacks is kept, so that saving the order does not drop it.
 */
export const placesOf = (preset: Preset): ReadonlyArray<Placed> => {
  const prompts = new Map<string, Prompt>();
  for (const value of list(preset.prompts)) {
    const prompt = promptOf(value);
    if (prompt !== undefined && !prompts.has(prompt.identifier))
      prompts.set(prompt.identifier, prompt);
  }
  const seen = new Set<string>();
  const placed: Array<Placed> = [];
  for (const value of orderOf(preset)) {
    const entry = record(value);
    const identifier = text(entry.identifier);
    if (identifier === "" || seen.has(identifier)) continue;
    seen.add(identifier);
    placed.push({ identifier, enabled: entry.enabled === true, prompt: prompts.get(identifier) });
  }
  for (const prompt of prompts.values())
    if (!seen.has(prompt.identifier))
      placed.push({ identifier: prompt.identifier, enabled: false, prompt });
  return placed;
};

/** The order as the server takes it. */
export const entriesOf = (places: ReadonlyArray<Placed>) =>
  places.map(({ identifier, enabled }) => ({ identifier, enabled }));

/**
 * The order with one prompt moved `by` places among the shown ones, the
 * places whose prompt the preset lacks staying where they are.
 */
export const moved = (
  places: ReadonlyArray<Placed>,
  identifier: string,
  by: -1 | 1,
): ReadonlyArray<Placed> => {
  const shown = places.flatMap((place, index) => (place.prompt === undefined ? [] : [index]));
  const at = shown.findIndex((index) => places[index]?.identifier === identifier);
  const from = shown[at];
  const to = shown[at + by];
  if (from === undefined || to === undefined) return places;
  const next = [...places];
  const a = next[from];
  const b = next[to];
  if (a === undefined || b === undefined) return places;
  next[from] = b;
  next[to] = a;
  return next;
};

/** The order with one prompt turned on or off. */
export const toggled = (
  places: ReadonlyArray<Placed>,
  identifier: string,
  enabled: boolean,
): ReadonlyArray<Placed> =>
  places.map((place) => (place.identifier === identifier ? { ...place, enabled } : place));
