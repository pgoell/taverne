import { describe, expect, it } from "vitest";
import { entriesOf, moved, placesOf, toggled } from "./order.ts";

const preset = {
  prompts: [
    { identifier: "main", name: "Main Prompt", role: "system", content: "Be {{char}}." },
    { identifier: "chatHistory", name: "Chat History", marker: true },
    { identifier: "jailbreak", name: "Post-History", content: "Stay in character." },
    { identifier: "extra", name: "Unordered" },
  ],
  prompt_order: [
    { character_id: 100000, order: [{ identifier: "jailbreak", enabled: true }] },
    {
      character_id: 100001,
      order: [
        { identifier: "main", enabled: true },
        { identifier: "gone", enabled: true },
        { identifier: "chatHistory", enabled: true },
        { identifier: "jailbreak", enabled: false },
      ],
    },
  ],
};

const ids = (places: ReturnType<typeof placesOf>) => places.map((place) => place.identifier);

describe("placesOf", () => {
  it("follows the order SillyTavern's prompt manager reads, then the prompts it leaves out as off", () => {
    const places = placesOf(preset);
    expect(ids(places)).toEqual(["main", "gone", "chatHistory", "jailbreak", "extra"]);
    expect(places.map((place) => place.enabled)).toEqual([true, true, true, false, false]);
    expect(places[1]?.prompt).toBeUndefined();
    expect(places[2]?.prompt?.marker).toBe(true);
  });

  it("shows every prompt as off when only another character's order exists", () => {
    const places = placesOf({ ...preset, prompt_order: preset.prompt_order.slice(0, 1) });
    expect(ids(places)).toEqual(["main", "chatHistory", "jailbreak", "extra"]);
    expect(places.every((place) => !place.enabled)).toBe(true);
  });

  it("reads a preset without prompts or order as empty", () => {
    expect(placesOf({})).toEqual([]);
  });
});

describe("moved", () => {
  it("swaps with the next shown prompt, keeping a missing one in its place", () => {
    const places = moved(placesOf(preset), "main", 1);
    expect(ids(places)).toEqual(["chatHistory", "gone", "main", "jailbreak", "extra"]);
  });

  it("leaves the order alone at either end", () => {
    const places = placesOf(preset);
    expect(moved(places, "main", -1)).toBe(places);
    expect(moved(places, "extra", 1)).toBe(places);
  });
});

describe("toggled", () => {
  it("turns one prompt on and sends every place back", () => {
    expect(entriesOf(toggled(placesOf(preset), "extra", true))).toEqual([
      { identifier: "main", enabled: true },
      { identifier: "gone", enabled: true },
      { identifier: "chatHistory", enabled: true },
      { identifier: "jailbreak", enabled: false },
      { identifier: "extra", enabled: true },
    ]);
  });
});
