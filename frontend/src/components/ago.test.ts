import { describe, expect, it } from "vitest";
import { ago } from "./ago.ts";

const now = Date.parse("2026-11-29T12:00:00Z");

describe("ago", () => {
  it("names the largest whole unit", () => {
    expect(ago("2026-11-29T11:58:30Z", now)).toBe("1m ago");
    expect(ago("2026-11-26T12:00:00Z", now)).toBe("3d ago");
    expect(ago("2026-11-01T12:00:00Z", now)).toBe("4w ago");
  });

  it("reads epoch milliseconds and calls under a minute now", () => {
    expect(ago(now - 20_000, now)).toBe("just now");
  });

  it("leaves a date it cannot read empty", () => {
    expect(ago("yesterday-ish", now)).toBe("");
    expect(ago(null, now)).toBe("");
  });
});
