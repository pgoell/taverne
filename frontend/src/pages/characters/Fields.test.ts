import { describe, expect, it } from "vitest";
import type { CardData } from "../../queries/characters/ReadCard.ts";
import { worldOf } from "./Fields.ts";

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
