/** @vitest-environment jsdom */
import type { Html } from "@effect/ui/html";
import { describe, expect, it } from "vitest";
import type { Characters_Entry, Chats_RecentChat } from "../../api/generated.ts";
import { formatPreview, Snippet } from "./Snippet.ts";
import {
  chatStats,
  chipsOf,
  filterAndSort,
  isCardFile,
  manualImportHint,
  partitionChips,
  toggleTag,
} from "./tagChips.ts";

const tag = (name: string) => ({
  class: () => ({ children: (text: string) => `<${name}>${text}</${name}>` }),
});
const h = { em: tag("em"), span: tag("span") } as unknown as Html.H<never>;

describe("Snippet", () => {
  it("marks closed actions and speech", () => {
    expect(Snippet(h, '*smiles* "Hi." Then **bold**.')).toEqual([
      "<em>smiles</em>",
      " ",
      '<span>"Hi."</span>',
      " Then bold.",
    ]);
  });

  it("leaves an unclosed action or quote as typed", () => {
    expect(Snippet(h, "*smiles softly")).toEqual(["*smiles softly"]);
    expect(Snippet(h, '*nods* *leans "Hello there')).toEqual([
      "<em>nods</em>",
      ' *leans "Hello there',
    ]);
  });
});

describe("formatPreview", () => {
  const plain = { scripts: [], char: "Hana", user: "David" };

  it("drops empty placeholders and internal-state tracker blocks", () => {
    expect(formatPreview("[The chat is empty]", plain)).toBe("");
    expect(formatPreview("[The message is empty]", plain)).toBe("");
    expect(
      formatPreview(
        "Hana smiled.\n\n<!-- GFX_START -->\n<internal_states><details><summary>States</summary></details></internal_states>\n<!-- GFX_END -->",
        plain,
      ),
    ).toBe("Hana smiled.");
  });

  it("runs display scripts at depth 0 with character and user names", () => {
    const withScript = {
      ...plain,
      scripts: [
        {
          find: "/<ooc>[\\s\\S]*?<\\/ooc>/gi",
          replace: "",
          trim: [],
          placement: [2],
          min_depth: null,
          max_depth: null,
          substitute: "none" as const,
        },
        {
          find: "/\\bHi\\b/",
          replace: "Hello {{user}} from {{char}}",
          trim: [],
          placement: [2],
          min_depth: 0,
          max_depth: 0,
          substitute: "none" as const,
        },
      ],
    };
    expect(formatPreview("<ooc>note</ooc>Hi!", withScript)).toBe("Hello David from Hana!");
  });
});

const entry = (
  overrides: Partial<Characters_Entry> & { stem: string; name: string },
): Characters_Entry => ({
  fav: false,
  modified: 1000,
  size: 100,
  tag_ids: [],
  tags: [],
  ...overrides,
});

describe("library filtering and sorting", () => {
  const cards: ReadonlyArray<Characters_Entry> = [
    entry({ stem: "zeta", name: "Zeta", fav: true, modified: 300, tags: ["Sci-Fi", "OC"] }),
    entry({ stem: "aria", name: "Aria", fav: false, modified: 500, tags: ["Fantasy", "OC"] }),
    entry({ stem: "mira", name: "Mira", fav: true, modified: 100, tags: ["Fantasy"] }),
  ];
  const recent: ReadonlyArray<Chats_RecentChat> = [
    {
      card: "mira",
      name: "c1",
      last_date: "2026-01-03T00:00:00Z",
      messages: 5,
      last_message: "",
      size: "1 KB",
    },
    {
      card: "aria",
      name: "c2",
      last_date: "2026-01-02T00:00:00Z",
      messages: 40,
      last_message: "",
      size: "2 KB",
    },
    {
      card: "aria",
      name: "c3",
      last_date: "2026-01-01T00:00:00Z",
      messages: 15,
      last_message: "",
      size: "1 KB",
    },
  ];
  const chips = chipsOf(cards, []);
  const stats = chatStats(recent);

  it("combines multiple selected tags with AND logic and toggles case-insensitively", () => {
    const picked = toggleTag(toggleTag([], "Fantasy"), "OC");
    expect(picked).toEqual(["Fantasy", "OC"]);
    expect(toggleTag(picked, "oc")).toEqual(["Fantasy"]);

    const matched = filterAndSort(cards, chips, stats, {
      query: "",
      favourites: false,
      tags: picked,
      sort: "name",
    });
    expect(matched.map((c) => c.stem)).toEqual(["aria"]);
  });

  it("filters by query across names and tags and supports favourites", () => {
    const byTag = filterAndSort(cards, chips, stats, {
      query: "sci-fi",
      favourites: true,
      tags: [],
      sort: "name",
    });
    expect(byTag.map((c) => c.stem)).toEqual(["zeta"]);
  });

  it("sorts by recent, name, modified, and total messages", () => {
    const base = { query: "", favourites: false, tags: [] };
    expect(
      filterAndSort(cards, chips, stats, { ...base, sort: "recent" }).map((c) => c.stem),
    ).toEqual(["mira", "aria", "zeta"]);
    expect(
      filterAndSort(cards, chips, stats, { ...base, sort: "name" }).map((c) => c.stem),
    ).toEqual(["aria", "mira", "zeta"]);
    expect(
      filterAndSort(cards, chips, stats, { ...base, sort: "modified" }).map((c) => c.stem),
    ).toEqual(["aria", "zeta", "mira"]);
    expect(
      filterAndSort(cards, chips, stats, { ...base, sort: "messages" }).map((c) => c.stem),
    ).toEqual(["aria", "mira", "zeta"]);
  });

  it("leaves unparseable chat dates as null instead of epoch 0", () => {
    const parsed = chatStats([
      {
        card: "old",
        name: "legacy",
        last_date: "not a real date",
        messages: 3,
        last_message: "",
        size: "1 KB",
      },
    ]);
    expect(parsed.get("old")).toEqual({ time: null, chat: "legacy", messages: 3 });
  });

  it("recognizes supported character card file extensions", () => {
    expect(isCardFile({ name: "hero.PNG" })).toBe(true);
    expect(isCardFile({ name: "card.charx" })).toBe(true);
    expect(isCardFile({ name: "export.byaf" })).toBe(true);
    expect(isCardFile({ name: "notes.txt" })).toBe(false);
  });

  it("orders tag chips by popularity, keeps active selections visible, and avoids +1 orphans", () => {
    const many = [
      entry({ stem: "c1", name: "C1", tags: ["Common", "Alpha", "Rare1"] }),
      entry({ stem: "c2", name: "C2", tags: ["Common", "Beta", "Rare2"] }),
      entry({ stem: "c3", name: "C3", tags: ["Common", "Alpha", "Rare3"] }),
      entry({ stem: "c4", name: "C4", tags: ["Rare4", "Rare5"] }),
    ];
    const all = chipsOf(many, []);

    const collapsed = partitionChips(all, ["Rare5"], 3);
    expect(collapsed.ordered.slice(0, 3).map((chip) => chip.name)).toEqual([
      "Common",
      "Alpha",
      "Beta",
    ]);
    expect(collapsed.visible.map((chip) => chip.name)).toEqual(["Rare5", "Common", "Alpha"]);
    expect(collapsed.hiddenCount).toBe(all.length - 3);

    const noOrphan = partitionChips(all, [], all.length - 1);
    expect(noOrphan.hiddenCount).toBe(0);
    expect(noOrphan.visible).toHaveLength(all.length);
  });

  it("detects JanitorAI and JannyAI URLs and builds a browser download link", () => {
    expect(
      manualImportHint(
        "https://janitorai.com/characters/1a2b3c4d-5e6f-7a8b-9c0d-1e2f3a4b5c6d_character-jan",
      ),
    ).toEqual({
      downloadPage: "https://jannyai.com/characters/1a2b3c4d-5e6f-7a8b-9c0d-1e2f3a4b5c6d",
    });
    expect(
      manualImportHint(
        "  https://www.JANITORAI.com/characters/1A2B3C4D-5E6F-7A8B-9C0D-1E2F3A4B5C6D_character-jan  ",
      ),
    ).toEqual({
      downloadPage: "https://jannyai.com/characters/1a2b3c4d-5e6f-7a8b-9c0d-1e2f3a4b5c6d",
    });
    expect(
      manualImportHint("https://jannyai.com/characters/1a2b3c4d-5e6f-7a8b-9c0d-1e2f3a4b5c6d"),
    ).toEqual({
      downloadPage: "https://jannyai.com/characters/1a2b3c4d-5e6f-7a8b-9c0d-1e2f3a4b5c6d",
    });
    expect(manualImportHint("https://janitorai.com/")).toEqual({ downloadPage: null });
    expect(
      manualImportHint(
        "https://janitorai.com.example.com/characters/1a2b3c4d-5e6f-7a8b-9c0d-1e2f3a4b5c6d",
      ),
    ).toBeNull();
    expect(manualImportHint("https://chub.ai/characters/kate/test-card")).toBeNull();
    expect(manualImportHint("javascript:alert(1)")).toBeNull();
    expect(manualImportHint("not a url")).toBeNull();
  });
});
