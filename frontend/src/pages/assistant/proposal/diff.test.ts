import { describe, expect, it } from "vitest";
import { diffList, diffText, mergeKeepingExisting } from "./diff.ts";
import { shownField } from "./format.ts";
import { formatForEdit, parseEditedValue } from "./ProposalCard.ts";

describe("diffText", () => {
  it("computes word-level additions and removals", () => {
    const segments = diffText("The quiet docks at dawn.", "The foggy docks at midnight.");
    expect(segments.some((s) => s.kind === "del" && s.text.includes("quiet"))).toBe(true);
    expect(segments.some((s) => s.kind === "add" && s.text.includes("foggy"))).toBe(true);
    expect(segments.some((s) => s.kind === "same" && s.text.includes("docks"))).toBe(true);
  });

  it("handles empty before and empty after", () => {
    expect(diffText("", "New text")).toEqual([{ kind: "add", text: "New text" }]);
    expect(diffText("Old text", "")).toEqual([{ kind: "del", text: "Old text" }]);
    expect(diffText("Same", "Same")).toEqual([{ kind: "same", text: "Same" }]);
  });

  it("falls back to line diff for very long text", () => {
    const base = Array.from({ length: 450 }, (_, i) => `word${i}`).join(" ");
    const before = `${base}\nline two`;
    const after = `${base}\nline TWO`;
    const segments = diffText(before, after);
    expect(segments.some((s) => s.kind === "del" && s.text === "line two")).toBe(true);
    expect(segments.some((s) => s.kind === "add" && s.text === "line TWO")).toBe(true);
  });
});

describe("diffList & mergeKeepingExisting", () => {
  it("counts added and removed items cleanly", () => {
    const diff = diffList(["a", "b", "c"], ["b", "d"]);
    expect(diff.removedCount).toBe(2);
    expect(diff.addedCount).toBe(1);
    expect(diff.items.filter((item) => item.kind === "del").map((item) => item.value)).toEqual([
      "a",
      "c",
    ]);
    expect(diff.items.filter((item) => item.kind === "same").map((item) => item.value)).toEqual([
      "b",
    ]);
    expect(diff.items.filter((item) => item.kind === "add").map((item) => item.value)).toEqual([
      "d",
    ]);
  });

  it("preserves every existing item while appending additions", () => {
    expect(mergeKeepingExisting(["one", "two"], ["two", "three"])).toEqual(["one", "two", "three"]);
  });
});

describe("shownField", () => {
  it("formats enum numbers according to target area", () => {
    expect(shownField("position", 0, "lorebook_entry")).toBe("Before character");
    expect(shownField("position", 7, "lorebook_entry")).toBe("Outlet");
    expect(shownField("position", 0, "persona")).toBe("In prompt");
    expect(shownField("position", 9, "persona")).toBe("Nowhere");
    expect(shownField("role", 2, "persona")).toBe("Assistant");
    expect(shownField("selectiveLogic", 3, "lorebook_entry")).toBe("AND ALL");
    expect(shownField("injection_position", 1, "prompt")).toBe("In chat at depth");
  });
});

describe("inline edit formatting and parsing", () => {
  it("round-trips short lists, long lists, booleans and numbers", () => {
    expect(parseEditedValue(["noir"], "noir, mystery, drama")).toEqual([
      "noir",
      "mystery",
      "drama",
    ]);
    const longList = ["A".repeat(90), "B".repeat(90)];
    const serialized = formatForEdit(longList);
    expect(parseEditedValue(longList, serialized)).toEqual(longList);
    expect(parseEditedValue(false, "true")).toBe(true);
    expect(parseEditedValue(0.7, "0.45")).toBe(0.45);
    expect(parseEditedValue([2], "1, 2")).toEqual([1, 2]);
  });
});
