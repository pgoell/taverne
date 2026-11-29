import type { Characters_Entry, Tags_Shown } from "../../api/generated.ts";

/** One tag of the gallery, by name: its colours and the cards that carry it. */
export interface Chip {
  readonly name: string;
  readonly color: string;
  readonly text: string;
  readonly cards: ReadonlySet<string>;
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

/** The tags a card shows on itself, leaving out those marked to stay off it. */
export const tagsOn = (
  stem: string,
  chips: ReadonlyArray<Chip>,
  tags: ReadonlyArray<Tags_Shown>,
) => {
  const hidden = new Set(
    tags.filter((tag) => tag.hidden_on_card).map((tag) => tag.name.toLowerCase()),
  );
  return chips.filter((chip) => chip.cards.has(stem) && !hidden.has(chip.name.toLowerCase()));
};

/** The colour dot of a tag's filter button. */
export const dotStyle = (chips: ReadonlyArray<Chip>, name: string) => {
  const color = chips.find((chip) => chip.name === name)?.color ?? "";
  return color === "" ? {} : { "background-color": color };
};

/** The colours of a tag chip, or none for the default look. */
export const chipStyle = (chip: Chip) => ({
  ...(chip.color === "" ? {} : { "background-color": chip.color }),
  ...(chip.text === "" ? {} : { color: chip.text }),
});
