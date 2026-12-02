import { describe, expect, it } from "vitest";
import { headingOf, isNew, neededOf, placeOf, targetOf } from "./targets.ts";

describe("targetOf", () => {
  it("drops the ids the server left null", () => {
    expect(targetOf({ area: "lorebook_entry", lorebook: "Harbour", uid: null })).toEqual({
      area: "lorebook_entry",
      lorebook: "Harbour",
    });
  });

  it("keeps an id the server sent", () => {
    expect(targetOf({ area: "quick_reply", set: "Moves", id: 3 })).toEqual({
      area: "quick_reply",
      set: "Moves",
      id: 3,
    });
  });
});

describe("a target", () => {
  it("is new when it names no id", () => {
    expect(isNew({ area: "regex" })).toBe(true);
    expect(isNew({ area: "regex", id: "a" })).toBe(false);
    expect(isNew({ area: "persona", avatar: "ada.png" })).toBe(false);
  });

  it("heads its card by what it makes or changes", () => {
    expect(headingOf({ area: "lorebook_entry", lorebook: "Harbour" }, "Harbour: The docks")).toBe(
      "New lorebook entry: Harbour: The docks",
    );
    expect(headingOf({ area: "prompt", preset: "Default", identifier: "main" }, "Main")).toBe(
      "Changes to Main",
    );
    expect(headingOf({ area: "preset", preset: "Default" }, "Default")).toBe("Samplers of Default");
  });

  it("keeps the name of a new character", () => {
    expect(neededOf({ area: "character" })).toBe("name");
    expect(neededOf({ area: "character", card: "Bea" })).toBeUndefined();
  });

  it("links to where the change shows", () => {
    expect(placeOf({ area: "lorebook_entry", lorebook: "Harbour" }, "x", "Harbour")).toEqual({
      href: "/worlds?name=Harbour",
      label: "Open Harbour",
    });
    expect(placeOf({ area: "character" }, "Mira", "Mira1")?.href).toBe("/characters/Mira1");
    expect(placeOf({ area: "regex" }, "x", "id")).toBeUndefined();
  });
});
