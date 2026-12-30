/** @vitest-environment jsdom */
import { describe, expect, it } from "vitest";
import { render } from "../Prose.ts";
import type { DisplayScript } from "./display.ts";
import { display } from "./display.ts";
import { collapseInternalStateMarkup, foldTrackers, stripInternalStates } from "./trackers.ts";

/** The end of one of Marilyn's replies, its trackers written as plain Markdown. */
const reply = `[ 🕰️ 2:14 PM | 📍 David's Apartment - Bedroom ]

---

<orchid>"Please don't l-leave me."</orchid>

---

**BONDS**
- **Marilyn** ↔ **David** | BOND: +6 | Sparks: +12 | Grudge: 0
- **Ryan** ↔ **David** | BOND: +8 | Sparks: 0 | Grudge: 0

**CHEKHOV GUN**
- [BULLET: Marilyn's phone diary] — **FIRED** (David discovered the diary)
- [BULLET: Ryan's slip] (weight: 2, age: 1/12) [secret] [depends: Ryan alone with Marilyn]

**NPC THOUGHTS**
- **Marilyn** — *How much did he read? Did he see the word "love" next to it?*
- **Ryan** *(off-screen)* — *Stop thinking about her. Stop.*


---`;

const shown = (text: string) => {
  const root = document.createElement("div");
  root.innerHTML = render(text, "allowed").html;
  return root;
};

describe("trackers written as plain Markdown", () => {
  it("fold into one internal states block under the story", () => {
    const root = shown(foldTrackers(reply));
    const outer = root.querySelector("internal_states > details");
    expect(outer?.querySelector(":scope > summary")?.textContent).toBe("Internal states 3");
    const sections = [...(outer?.querySelectorAll(":scope > details") ?? [])];
    expect(sections.map((section) => section.querySelector("summary")?.textContent)).toEqual([
      "BONDS",
      "CHEKHOV GUN",
      "NPC THOUGHTS",
    ]);
    expect(sections[0]?.querySelectorAll(".custom-tracker-row")).toHaveLength(2);
    expect(sections[2]?.querySelector(".custom-tracker-quote")?.textContent).toContain(
      "How much did he read?",
    );
  });

  it("keep the story and its first break, and drop the break before the trackers", () => {
    const root = shown(foldTrackers(reply));
    expect(root.querySelectorAll("hr")).toHaveLength(1);
    expect(root.querySelector("orchid")?.textContent).toContain("Please don't");
    expect(root.textContent).not.toContain("**");
  });

  it("are styled by a display script written for the internal states tag", () => {
    const gfx: DisplayScript = {
      find: String.raw`/<internal_states>([\s\S]*?)<\/internal_states>/g`,
      replace: '<div class="gfx">$1</div>',
      trim: [],
      placement: [2],
      substitute: "none",
    };
    const text = display(
      foldTrackers(reply),
      { scripts: [gfx], char: "Marilyn", user: "David" },
      { placement: 2, depth: 0 },
    );
    const root = shown(text);
    expect(root.querySelectorAll(".custom-gfx > details > details")).toHaveLength(3);
    expect(root.querySelector(".custom-gfx .custom-tracker-head strong")?.textContent).toBe(
      "Marilyn",
    );
  });

  it("show each number as a chip coloured by its sign", () => {
    const row = shown(foldTrackers(reply)).querySelector(".custom-tracker-row");
    const chips = [...(row?.querySelectorAll(".custom-tracker-chip") ?? [])];
    expect(chips.map((chip) => chip.textContent)).toEqual(["BOND +6", "Sparks +12", "Grudge 0"]);
    expect(chips.map((chip) => chip.className)).toEqual([
      "custom-tracker-chip custom-tracker-up",
      "custom-tracker-chip custom-tracker-up",
      "custom-tracker-chip custom-tracker-even",
    ]);
    expect(row?.querySelector(".custom-tracker-head")?.textContent).toBe("Marilyn ↔ David");
  });

  it("set a labelled entry's details apart as badges", () => {
    const items = [...shown(foldTrackers(reply)).querySelectorAll(".custom-tracker-item")];
    const fired = items[0];
    expect(fired?.querySelector(".custom-tracker-head")?.textContent).toBe("Marilyn's phone diary");
    expect(fired?.querySelector(".custom-tracker-status")?.textContent).toBe("FIRED");
    expect(fired?.querySelector(".custom-tracker-note")?.textContent).toBe(
      "David discovered the diary",
    );
    const slip = items[1];
    expect(
      [...(slip?.querySelectorAll(".custom-tracker-chip") ?? [])].map((c) => c.textContent),
    ).toEqual(["weight: 2", "age: 1/12", "secret", "depends: Ryan alone with Marilyn"]);
    expect(slip?.querySelector(".custom-tracker-secret")?.textContent).toBe("secret");
  });

  it("leave a text alone that ends in story", () => {
    const story = "**Chapter one**\n- a list in the story\n\nAnd then she left.";
    expect(foldTrackers(story)).toBe(story);
  });

  it("leave one section alone, which a story may well end with", () => {
    const one = "She smiles.\n\n**Inventory**\n- a key";
    expect(foldTrackers(one)).toBe(one);
  });

  it("leave a reply alone that already draws its own block", () => {
    const own = "Hi.\n\n<internal_states>\n**BONDS**\n- a\n\n**QUESTS**\n- b\n</internal_states>";
    expect(foldTrackers(own)).toBe(own);
  });

  it("stay folded while the next section's heading streams in", () => {
    const two = "Hi.\n\n---\n\n**BONDS**\n- a\n\n**QUESTS**\n- b\n\n";
    for (const tail of [
      "**NPC",
      "**NPC TH**",
      "**NPC THOUGHTS**",
      "-",
      "- ",
      "1.",
      "**NPC THOUGHTS**\n-",
      "**NPC THOUGHTS**\n- ",
      "**NPC THOUGHTS**\n1.",
    ]) {
      const text = foldTrackers(two + tail);
      expect(text).toContain("<internal_states>");
      expect(text.endsWith(tail)).toBe(true);
    }
  });

  it("leave a finished reply alone that ends in a line of story after its lists", () => {
    const story = "Story.\n\n**BONDS**\n- a\n\n**QUESTS**\n- b\n\n**She smiled.** Then she left.";
    expect(foldTrackers(story)).toBe(story);
  });

  it("keep a detail's words together when only its first part names a key", () => {
    const text =
      "Hi.\n\n**BONDS**\n- a\n\n**GUNS**\n- [BULLET: slip] (depends: Ryan, alone with her, weight: 2)";
    const chips = [...shown(foldTrackers(text)).querySelectorAll(".custom-tracker-chip")];
    expect(chips.map((chip) => chip.textContent)).toEqual([
      "depends: Ryan, alone with her",
      "weight: 2",
    ]);
  });

  it("tucks arriving streaming lines into an updating indicator instead of flickering raw text", () => {
    const two = "Hi.\n\n---\n\n**BONDS**\n- a\n\n**QUESTS**\n- b\n\n";
    const text = foldTrackers(`${two}**NPC THOUGHTS**\n- `, true);
    expect(text).toContain("<internal_states>");
    expect(text).toContain("tracker-updating");
    expect(text).not.toContain("**NPC THOUGHTS**");
  });

  it("folds sections that use key-value metadata lines alongside bullets", () => {
    const text =
      "Story.\n\n---\n\n**STATUS**\nTurn: 19\nLocation: Hallway\n\n**BONDS**\n- A ↔ B | BOND: +2";
    expect(foldTrackers(text)).toContain("<internal_states>");
  });

  it("fold a block that streams in as soon as it has two sections", () => {
    expect(foldTrackers("Hi.\n\n---\n\n**BONDS**\n- a\n\n**QUE")).not.toContain(
      "<internal_states>",
    );
    expect(foldTrackers("Hi.\n\n---\n\n**BONDS**\n- a\n\n**QUESTS**\n- b")).toContain(
      "<internal_states>",
    );
  });

  it("collapses open details inside internal_states and strips internal_states when hidden", () => {
    const open =
      'Story.\n\n<!-- GFX_START -->\n<internal_states>\n<details open><summary>State</summary>\n<details open="open"><summary>Bonds</summary>- A</details>\n</details>\n</internal_states>\n<!-- GFX_END -->';
    const collapsed = collapseInternalStateMarkup(open);
    expect(collapsed).not.toMatch(/<details\b[^>]*\bopen\b/i);
    expect(stripInternalStates(open)).toBe("Story.");
    expect(stripInternalStates(foldTrackers(reply))).not.toContain("BONDS");
    expect(stripInternalStates(foldTrackers(reply))).toContain("Please don't l-leave me.");
  });
});
