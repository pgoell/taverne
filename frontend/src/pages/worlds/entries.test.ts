import { describe, expect, it } from "vitest";
import { entriesOf, nameTaken, withField, withNewEntry, withoutEntry } from "./entries.ts";

const world = {
  name: "Eldoria",
  extensions: { kept: true },
  entries: {
    "3": { uid: 3, comment: "second", displayIndex: 1, customThing: "keep me" },
    "7": { uid: 7, comment: "first", displayIndex: 0 },
  },
};

describe("lorebook entries", () => {
  it("lists entries by displayIndex", () => {
    expect(entriesOf(world).map(([uid]) => uid)).toEqual(["7", "3"]);
  });

  it("changes one field and keeps every other key", () => {
    const changed = withField(world, "3", "content", "The glade.");
    expect(changed.extensions).toEqual({ kept: true });
    expect(changed.entries).toEqual({
      ...world.entries,
      "3": { ...world.entries["3"], content: "The glade." },
    });
  });

  it("adds an entry after the highest uid, at the end of the list", () => {
    const [added, uid] = withNewEntry(world);
    expect(uid).toBe("8");
    expect(entriesOf(added).map(([id]) => id)).toEqual(["7", "3", "8"]);
    expect(entriesOf(added)[2]?.[1]).toMatchObject({
      uid: 8,
      displayIndex: 2,
      order: 100,
      key: [],
    });
  });

  it("removes an entry", () => {
    expect(Object.keys(withoutEntry(world, "7").entries as object)).toEqual(["3"]);
  });
});

describe("nameTaken", () => {
  it("matches the name the server would file it under", () => {
    expect(nameTaken("Eldoria.", ["Eldoria"])).toBe(true);
    expect(nameTaken("Eld?oria", ["Eldoria"])).toBe(true);
    expect(nameTaken("eldoria ", ["Eldoria"])).toBe(true);
    expect(nameTaken("City of Brass", ["Eldoria"])).toBe(false);
  });
});
