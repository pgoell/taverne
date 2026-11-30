import { describe, expect, it } from "vitest";
import { type Candidate, draw, REMEMBERED, remember, weightOf } from "./odds.ts";

const DAY = 24 * 3600 * 1000;
const now = 1_800_000_000_000;

const candidate = (stem: string, last: number | null, fav = false): Candidate => ({
  stem,
  name: stem,
  fav,
  last,
});

describe("weightOf", () => {
  it("favours a character with no recent chat over one chatted today", () => {
    expect(weightOf(candidate("new", null), now)).toBe(1);
    expect(weightOf(candidate("today", now - 60_000), now)).toBeLessThan(0.1);
  });

  it("brings a character back into favour as its last chat ages", () => {
    const week = weightOf(candidate("week", now - 7 * DAY), now);
    const month = weightOf(candidate("month", now - 30 * DAY), now);
    expect(week).toBeGreaterThan(0.5);
    expect(month).toBeGreaterThan(week);
    expect(month).toBeLessThan(1);
  });

  it("gives a favourite better odds", () => {
    expect(weightOf(candidate("fav", null, true), now)).toBeGreaterThan(1);
  });
});

describe("draw", () => {
  const cast = [candidate("old", now - 60 * DAY), candidate("fresh", now), candidate("new", null)];

  it("lands on each character in proportion to its odds", () => {
    const counts = new Map<string, number>();
    for (let at = 0; at < 1000; at++) {
      const stem = draw(cast, [], at / 1000, now)?.stem ?? "";
      counts.set(stem, (counts.get(stem) ?? 0) + 1);
    }
    expect(counts.get("fresh") ?? 0).toBeLessThan(60);
    expect(counts.get("old") ?? 0).toBeGreaterThan(400);
    expect(counts.get("new") ?? 0).toBeGreaterThan(400);
  });

  it("leaves out recent picks while anyone else is left", () => {
    for (const roll of [0, 0.5, 0.999])
      expect(draw(cast, ["old", "new"], roll, now)?.stem).toBe("fresh");
    expect(draw(cast, ["old", "new", "fresh"], 0, now)?.stem).toBe("old");
  });

  it("has nothing to draw from no candidates", () => {
    expect(draw([], [], 0.3, now)).toBeUndefined();
  });
});

describe("remember", () => {
  it("keeps the newest picks, at most half as many as there are characters", () => {
    expect(remember(["a", "b"], "c", 4)).toEqual(["b", "c"]);
    expect(remember(["a"], "b", 3)).toEqual(["b"]);
    expect(remember(["a"], "a", 1)).toEqual([]);
  });

  it("moves a repeat to the end and stops at its limit", () => {
    const many = Array.from({ length: REMEMBERED }, (_, at) => `c${at}`);
    expect(remember(many, "c0", 100)).toEqual([...many.slice(1), "c0"]);
    expect(remember(many, "x", 100)).toHaveLength(REMEMBERED);
  });
});
