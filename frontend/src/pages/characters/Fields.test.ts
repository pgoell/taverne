import { describe, expect, it } from "vitest";
import type { CardData } from "../../queries/characters/ReadCard.ts";
import { worldOf, worldOptions } from "./Fields.ts";

const card = (extensions: unknown) => ({ extensions }) as unknown as CardData;

describe("worldOf", () => {
  it("prefers the draft's lorebook over the card's", () => {
    expect(worldOf(card({ world: "Eldoria" }), card({ world: "City of Brass" }))).toBe(
      "City of Brass",
    );
    expect(worldOf(card({ world: "Eldoria" }), card({ world: "" }))).toBe("");
  });

  it("falls back to the card, and to none when extensions is not an object", () => {
    expect(worldOf(card({ world: "Eldoria" }), {} as CardData)).toBe("Eldoria");
    expect(worldOf(card(["world"]), {} as CardData)).toBe("");
  });
});

describe("worldOptions", () => {
  const labels = (names: ReadonlyArray<string> | undefined, current: string) =>
    worldOptions(names, current).map((option) => option.label);

  it("shows the linked lorebook by its plain name while the list is unknown", () => {
    expect(labels(undefined, "Eldoria")).toEqual(["None", "Eldoria"]);
  });

  it("marks it missing once a loaded list lacks it", () => {
    expect(labels(["City of Brass"], "Eldoria")).toEqual([
      "None",
      "Eldoria (missing)",
      "City of Brass",
    ]);
  });

  it("lists it once when the list has it", () => {
    expect(labels(["City of Brass", "Eldoria"], "Eldoria")).toEqual([
      "None",
      "City of Brass",
      "Eldoria",
    ]);
  });
});
