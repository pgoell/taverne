import { Locator, Scene } from "@effect/ui/testing";
import { Effect } from "effect";
import { describe, expect, it } from "vitest";
import {
  clampPosition,
  clampScale,
  fitInitialBox,
  MAX_SCALE,
  MIN_SCALE,
  normalizeDeltaDeg,
  OverlayGestures,
  resizeCursor,
  resizeFromCorner,
  transformFromPinch,
  wheelFactor,
} from "./gestures.ts";
import { Lightbox } from "./Lightbox.ts";

const dialogOf = (s: { readonly get: (locator: Locator.Locator) => Locator.Node }) => {
  const { attrs } = s.get(Locator.attr("role", "dialog"));
  if (attrs === undefined) throw new Error("The dialog has no attributes.");
  return { attrs };
};

describe("lightbox gestures math", () => {
  it("clamps scale within the overlay bounds", () => {
    expect(clampScale(0.1)).toBe(MIN_SCALE);
    expect(clampScale(10)).toBe(MAX_SCALE);
    expect(clampScale(1.23456)).toBe(1.235);
  });

  it("fits portrait, landscape, and small-viewport images into a compact initial box", () => {
    expect(fitInitialBox(1024, 1536, 1440, 900)).toEqual({ width: 267, height: 400 });
    expect(fitInitialBox(1280, 720, 1440, 900)).toEqual({ width: 300, height: 169 });
    expect(fitInitialBox(800, 1200, 360, 640)).toEqual({ width: 222, height: 333 });
  });

  it("wraps rotation deltas across the +-180 degree seam without jumping", () => {
    expect(normalizeDeltaDeg(10)).toBe(10);
    expect(normalizeDeltaDeg(350)).toBe(-10);
    expect(normalizeDeltaDeg(-350)).toBe(10);
    expect(normalizeDeltaDeg(-180)).toBe(180);
  });

  it("clamps overlay position so the center remains reachable inside the viewport", () => {
    expect(clampPosition(900, -800, 1000, 800)).toEqual({ x: 452, y: -352 });
    expect(clampPosition(25, -40, 1000, 800)).toEqual({ x: 25, y: -40 });
  });

  it("resizes from a corner while keeping the opposite corner pinned, even when rotated", () => {
    const start = { x: 0, y: 0, scale: 1, rotation: 0 };
    const grown = resizeFromCorner(start, "se", { width: 200, height: 300 }, { x: 20, y: 30 });
    expect(grown.scale).toBeCloseTo(1.1, 3);
    expect(grown.x).toBeCloseTo(10, 1);
    expect(grown.y).toBeCloseTo(15, 1);
    expect(grown.rotation).toBe(0);

    const rotatedStart = { x: 0, y: 0, scale: 1, rotation: 90 };
    const rotated = resizeFromCorner(
      rotatedStart,
      "se",
      { width: 200, height: 200 },
      { x: -20, y: 20 },
    );
    expect(rotated.scale).toBeCloseTo(1.1, 3);
    expect(rotated.x).toBeCloseTo(-10, 1);
    expect(rotated.y).toBeCloseTo(10, 1);
    expect(rotated.rotation).toBe(90);
  });

  it("transforms scale, freehand rotation, and midpoint pan together for two-finger gestures", () => {
    const start = { x: 0, y: 0, scale: 1, rotation: 0 };
    const viewport = { width: 1000, height: 800 };
    const next = transformFromPinch(
      start,
      { x: 450, y: 400 },
      { x: 550, y: 400 },
      { x: 500, y: 300 },
      { x: 500, y: 500 },
      viewport,
    );
    expect(next.scale).toBeCloseTo(2, 3);
    expect(next.rotation).toBeCloseTo(90, 1);
    expect(next.x).toBeCloseTo(0, 1);
    expect(next.y).toBeCloseTo(0, 1);
  });

  it("selects resize cursors aligned with the current rotation", () => {
    expect(resizeCursor("nw", 0)).toBe("cursor-nwse-resize");
    expect(resizeCursor("ne", 0)).toBe("cursor-nesw-resize");
    expect(resizeCursor("nw", 45)).toBe("cursor-ns-resize");
    expect(resizeCursor("ne", 45)).toBe("cursor-ew-resize");
  });

  it("computes bounded wheel zoom factors for scroll and trackpad pinch", () => {
    expect(wheelFactor(-100, false)).toBeGreaterThan(1);
    expect(wheelFactor(100, false)).toBeLessThan(1);
    expect(wheelFactor(-40, true)).toBeGreaterThan(wheelFactor(-40, false));
  });
});

describe("Lightbox", () => {
  it("renders as a non-modal floating overlay without zoom or 90-degree rotate buttons", () => {
    Effect.gen(function* () {
      const s = yield* Scene.make(Lightbox, {
        items: [{ src: "/img/mira.png", title: "Mira" }],
        index: 0,
      });

      const dialog = dialogOf(s);
      expect(dialog.attrs["aria-modal"]).toBe("false");

      s.expectMount(OverlayGestures({ src: "/img/mira.png", x: 0, y: 0, scale: 1, rotation: 0 }))
        .expect(Locator.attr("aria-label", "Zoom in"))
        .toBeAbsent()
        .expect(Locator.attr("aria-label", "Rotate left"))
        .toBeAbsent()
        .expect(Locator.attr("aria-label", "Drag to rotate"))
        .toHaveAttribute("tabindex", "0")
        .expect(Locator.attr("data-handle", "se"))
        .toExist()
        .click(Locator.attr("aria-label", "Close"))
        .emitted({ _tag: "Closed" });
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("opens tall images in scrollable full view automatically and lets users toggle back", () => {
    Effect.gen(function* () {
      const s = yield* Scene.make(Lightbox, {
        items: [{ src: "/img/tall.png", title: "Tall" }],
        index: 0,
      });

      s.mounted(OverlayGestures, {
        _tag: "Measured",
        src: "/img/tall.png",
        width: 133,
        height: 400,
      });
      expect(dialogOf(s).attrs["data-scroll-view"]).toBe("true");
      s.expect(Locator.attr("data-action", "backdrop"))
        .toExist()
        .expect(Locator.attr("aria-label", "Compact view"))
        .toExist()
        .expect(Locator.attr("data-handle", "se"))
        .toBeAbsent()
        .click(Locator.attr("aria-label", "Compact view"));
      expect(dialogOf(s).attrs["data-scroll-view"]).toBe("false");
      s.expect(Locator.attr("data-action", "backdrop"))
        .toBeAbsent()
        .expect(Locator.attr("aria-label", "Full view"))
        .toExist()
        .expect(Locator.attr("data-handle", "se"))
        .toExist();
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("applies direct-manipulation transforms, shows live angle while rotating, and supports keyboard and double-click resets", () => {
    Effect.gen(function* () {
      const s = yield* Scene.make(Lightbox, {
        items: [{ src: "/img/mira.png", title: "Mira" }],
        index: 0,
      });

      s.expectMount(OverlayGestures({ src: "/img/mira.png", x: 0, y: 0, scale: 1, rotation: 0 }))
        .mounted(OverlayGestures, {
          _tag: "Measured",
          src: "/img/mira.png",
          width: 260,
          height: 390,
        })
        .mounted(OverlayGestures, { _tag: "Started", mode: "rotate" })
        .mounted(OverlayGestures, {
          _tag: "Transformed",
          transform: { x: 40, y: -20, scale: 1.5, rotation: 37.4 },
        })
        .expect(Locator.text("37°"))
        .toExist()
        .mounted(OverlayGestures, { _tag: "Ended" })
        .expect(Locator.text("37°"))
        .toBeAbsent();

      const dialog = dialogOf(s);
      expect(dialog.attrs.style).toContain(
        "translate3d(calc(-50% + 40px), calc(-50% + -20px), 0) rotate(37.4deg)",
      );

      s.fire(Locator.attr("aria-label", "Drag to rotate"), "dblclick");
      const straightened = dialogOf(s);
      expect(straightened.attrs.style).toContain(
        "translate3d(calc(-50% + 40px), calc(-50% + -20px), 0) rotate(0deg)",
      );

      s.fire(Locator.attr("aria-label", "Drag to rotate"), "keydown", { key: "ArrowRight" });
      const stepped = dialogOf(s);
      expect(stepped.attrs.style).toContain("rotate(15deg)");

      s.fire(Locator.attr("aria-label", "Drag to rotate"), "keydown", { key: "Home" });
      const homed = dialogOf(s);
      expect(homed.attrs.style).toContain("rotate(0deg)");

      s.fire(Locator.attr("data-overlay-stage", "true"), "dblclick");
      const reset = dialogOf(s);
      expect(reset.attrs.style).toContain(
        "translate3d(calc(-50% + 0px), calc(-50% + 0px), 0) rotate(0deg)",
      );
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("follows controlled index across stepping and resets transform when the page switches pictures", () => {
    Effect.gen(function* () {
      const items = [
        { src: "/img/mira.png", title: "Mira" },
        { src: "/img/kael.png", title: "Kael" },
      ];
      const s = yield* Scene.make(Lightbox, { items, index: 0 });

      s.expectMount(OverlayGestures({ src: "/img/mira.png", x: 0, y: 0, scale: 1, rotation: 0 }))
        .expect(Locator.attr("aria-label", "Mira"))
        .toExist()
        .mounted(OverlayGestures, {
          _tag: "Transformed",
          transform: { x: 60, y: -30, scale: 1.6, rotation: 90 },
        });

      const rotated = dialogOf(s);
      expect(rotated.attrs.style).toContain("rotate(90deg)");

      s.props({ items, index: 1 }).expect(Locator.attr("aria-label", "Kael")).toExist();
      const pageSwitched = dialogOf(s);
      expect(pageSwitched.attrs.style).toContain(
        "translate3d(calc(-50% + 0px), calc(-50% + 0px), 0) rotate(0deg)",
      );

      s.click(Locator.attr("aria-label", "Previous image"))
        .emitted({ _tag: "RequestedIndex", index: 0 })
        .props({ items, index: 0 })
        .expect(Locator.attr("aria-label", "Mira"))
        .toExist();

      const returned = dialogOf(s);
      expect(returned.attrs.style).toContain(
        "translate3d(calc(-50% + 0px), calc(-50% + 0px), 0) rotate(0deg)",
      );
    }).pipe(Effect.scoped, Effect.runSync);
  });
});
