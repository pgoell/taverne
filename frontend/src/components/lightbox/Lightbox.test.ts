import type { View } from "@effect/ui";
import { Locator, Scene } from "@effect/ui/testing";
import { Effect } from "effect";
import { describe, expect, it } from "vitest";
import { clampScale, Lightbox, stepScale } from "./Lightbox.ts";

type RenderedElement = View.Element<unknown, unknown>;

describe("Lightbox", () => {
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

  it("mounts StageGestures on the image container rather than the dialog so controls stay clickable when zoomed", () => {
    Effect.gen(function* () {
      const s = yield* Scene.make(Lightbox, {
        items: [{ src: "/img/mira.png", title: "Mira" }],
        initialIndex: 0,
      });

      const dialog = s.get(Locator.attr("role", "dialog")) as unknown as RenderedElement;
      expect(dialog.mount).toBeUndefined();

      const stage = dialog.children.find(
        (child): child is RenderedElement =>
          typeof child === "object" &&
          child !== null &&
          "_tag" in child &&
          child._tag === "Element" &&
          child.mount?.name === "StageGestures",
      );
      expect(stage).toBeDefined();
      expect(
        stage?.children.some(
          (child) =>
            typeof child === "object" &&
            child !== null &&
            "_tag" in child &&
            child._tag === "Element" &&
            child.tag === "img",
        ),
      ).toBe(true);
      if (stage?.mount === undefined) throw new Error("expected StageGestures mount");

      s.expectMount(stage.mount)
        .click(Locator.attr("aria-label", "Zoom in"))
        .expect(Locator.text("125%"))
        .toExist()
        .click(Locator.attr("aria-label", "Close"))
        .emitted({ _tag: "Closed" });
    }).pipe(Effect.scoped, Effect.runSync);
  });
});
