import { describe, expect, it } from "vitest";
import { embeddedBookCount } from "../../characters/Fields.ts";
import { originLabel } from "../../chat/page/panels/PromptPanel.ts";
import { chatWorldOf } from "../ChatWorldPicker.ts";
import {
  entriesOf,
  nameTaken,
  validWorldName,
  withField,
  withNewEntry,
  withoutEntry,
} from "./entries.ts";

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

  it("handles non-numeric entry keys without NaN uids", () => {
    const mixed = {
      entries: {
        dragon: { uid: "dragon", comment: "Dragon", displayIndex: 0 },
        "2": { uid: 2, comment: "Town", displayIndex: 0 },
      },
    };
    expect(entriesOf(mixed).map(([id]) => id)).toEqual(["2", "dragon"]);
    const [added, uid] = withNewEntry(mixed);
    expect(uid).toBe("3");
    expect((added.entries as Record<string, { uid: unknown }>)["3"]?.uid).toBe(3);
  });

  it("removes an entry", () => {
    expect(Object.keys(withoutEntry(world, "7").entries as object)).toEqual(["3"]);
  });
});

describe("nameTaken and validWorldName", () => {
  it("matches the name the server would file it under", () => {
    expect(nameTaken("Eldoria.", ["Eldoria"])).toBe(true);
    expect(nameTaken("Eld?oria", ["Eldoria"])).toBe(true);
    expect(nameTaken("eldoria ", ["Eldoria"])).toBe(true);
    expect(nameTaken("City of Brass", ["Eldoria"])).toBe(false);
  });

  it("rejects empty and reserved file names", () => {
    expect(validWorldName("Eldoria")).toBe(true);
    expect(validWorldName("???")).toBe(false);
    expect(validWorldName("...")).toBe(false);
    expect(validWorldName("CON")).toBe(false);
    expect(validWorldName("nul")).toBe(false);
  });
});

describe("PromptPanel originLabel", () => {
  it("humanizes authorsNote and at-depth lorebook injection keys", () => {
    expect(originLabel({ kind: "prompt", identifier: "authorsNote" })).toBe("Author's note");
    expect(originLabel({ kind: "at_depth", depth: 4, parts: ["customDepthWI_4_0"] })).toBe(
      "At depth 4 - Lorebook",
    );
    expect(
      originLabel({
        kind: "at_depth",
        depth: 2,
        parts: ["customDepthWI_2_1", "2_floating_prompt"],
      }),
    ).toBe("At depth 2 - Lorebook (user), Author's note");
  });
});

describe("chatWorldOf and embeddedBookCount", () => {
  it("reads chat_metadata.world_info from a chat header", () => {
    expect(chatWorldOf({ chat_metadata: { world_info: "Atlas" } })).toBe("Atlas");
    expect(chatWorldOf({ chat_metadata: {} })).toBe("");
    expect(chatWorldOf(null)).toBe("");
  });

  it("counts embedded character_book entries for array and object shapes", () => {
    expect(embeddedBookCount({ character_book: { entries: [{}, {}] } })).toBe(2);
    expect(embeddedBookCount({ character_book: { entries: { "0": {} } } })).toBe(1);
    expect(embeddedBookCount({ character_book: { entries: [] } })).toBe(0);
    expect(embeddedBookCount({})).toBe(0);
  });
});
