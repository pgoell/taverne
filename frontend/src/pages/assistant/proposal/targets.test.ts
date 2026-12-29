import { describe, expect, it } from "vitest";
import { CharactersTag, ChatsTag } from "../../../queries/tags.ts";
import {
  headingOf,
  isNew,
  neededFieldsOf,
  neededOf,
  placeOf,
  tagsOf,
  targetOf,
} from "./targets.ts";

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

  it("locks required fields for every new target area", () => {
    expect(neededOf({ area: "character" })).toBe("name");
    expect(neededOf({ area: "character", card: "Bea" })).toBeUndefined();
    expect(neededFieldsOf({ area: "lorebook_entry", lorebook: "Harbour" })).toEqual(["comment"]);
    expect(neededFieldsOf({ area: "prompt", preset: "Default" })).toEqual(["name"]);
    expect(neededFieldsOf({ area: "regex" })).toEqual(["scriptName", "findRegex"]);
    expect(neededFieldsOf({ area: "quick_reply", set: "Moves" })).toEqual(["label"]);
  });

  it("links to the right settings section and updated entity names", () => {
    expect(
      placeOf({ area: "lorebook_entry", lorebook: "Harbour: East" }, "x", "Harbour East"),
    ).toEqual({
      href: "/worlds?name=Harbour%20East",
      label: "Open Harbour East",
    });
    expect(placeOf({ area: "character", card: "Bea" }, "Bea", "Bea", "Beatrice")).toEqual({
      href: "/characters/Bea",
      label: "Open Beatrice",
    });
    expect(placeOf({ area: "preset", preset: "Default" }, "Default", "Default")).toEqual({
      href: "/settings?section=generation",
      label: "Open generation settings",
    });
    expect(placeOf({ area: "regex" }, "x", "id")).toEqual({
      href: "/settings?section=media",
      label: "Open display & regex",
    });
  });

  it("invalidates both CharactersTag and ChatsTag for character edits", () => {
    expect(tagsOf({ area: "character", card: "Bea" })).toEqual([CharactersTag, ChatsTag]);
  });
});
