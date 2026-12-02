import { describe, expect, it } from "vitest";
import type { Sprite } from "../../../../queries/characters/ListSprites.ts";
import { spriteUrl } from "../../../../queries/characters/ListSprites.ts";
import { shownSprite } from "./Sprite.ts";

const sprite = (label: string, name: string): Sprite => ({ label, name, version: 7 });

const sprites = [
  sprite("joy", "joy"),
  sprite("joy", "joy-1"),
  sprite("joy", "joy-2"),
  sprite("anger", "anger"),
];

describe("shownSprite", () => {
  it("shows the file of the label the classifier named", () => {
    expect(shownSprite(sprites, "anger", "r1", true)?.name).toBe("anger");
  });

  it("shows nothing for no label and nothing the character has no sprite for", () => {
    expect(shownSprite(sprites, null, "r1", true)).toBeUndefined();
    expect(shownSprite(sprites, "", "r1", true)).toBeUndefined();
    expect(shownSprite(sprites, "grief", "r1", true)).toBeUndefined();
  });

  it("keeps one alternate per revision and takes another as the chat grows", () => {
    const names = ["r1", "r2", "r3", "r4", "r5", "r6"].map(
      (revision) => shownSprite(sprites, "joy", revision, true)?.name,
    );

    expect(names.every((name) => name?.startsWith("joy"))).toBe(true);
    expect(new Set(names).size).toBeGreaterThan(1);
    expect(shownSprite(sprites, "joy", "r1", true)?.name).toBe(names[0]);
  });

  it("keeps to the first alternate when alternates are off", () => {
    expect(shownSprite(sprites, "joy", "r1", false)?.name).toBe("joy");
    expect(shownSprite(sprites, "joy", "r9", false)?.name).toBe("joy");
  });
});

describe("spriteUrl", () => {
  it("reads the sprite under its version, both names escaped", () => {
    expect(spriteUrl("Bea Dunne", sprite("joy", "joy.expressive"))).toBe(
      "/api/characters/Bea%20Dunne/sprites/joy.expressive?v=7",
    );
  });
});
