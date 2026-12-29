import { describe, expect, it } from "vitest";
import { clampScale, shouldStartPan, stepScale } from "./Lightbox.ts";

describe("Lightbox zoom helpers", () => {
  it("clamps zoom scale between 0.5x and 5x", () => {
    expect(clampScale(0.1)).toBe(0.5);
    expect(clampScale(10)).toBe(5);
    expect(clampScale(1.256)).toBe(1.26);
  });

  it("steps zoom in and out cleanly", () => {
    expect(stepScale(1, "in")).toBe(1.25);
    expect(stepScale(1, "out")).toBe(0.8);
    expect(stepScale(5, "in")).toBe(5);
    expect(stepScale(0.5, "out")).toBe(0.5);
  });

  it("does not hijack clicks on control buttons while zoomed in", () => {
    const button = { closest: (sel: string) => (sel.includes("button") ? {} : null) };
    const img = { closest: () => null };
    expect(shouldStartPan(button, 2)).toBe(false);
    expect(shouldStartPan(img, 2)).toBe(true);
    expect(shouldStartPan(img, 1)).toBe(false);
  });
});
