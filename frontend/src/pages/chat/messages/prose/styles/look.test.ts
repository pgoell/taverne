/** @vitest-environment jsdom */
import { describe, expect, it } from "vitest";
import { render } from "../Prose.ts";

const styleOf = (html: string, text: string) => {
  const root = document.createElement("div");
  root.innerHTML = render(html, "allowed").html;
  const element = [...root.querySelectorAll<HTMLElement>("[style]")].find(
    (candidate) => candidate.textContent === text,
  );
  return element?.getAttribute("style") ?? "";
};

const declaration = (style: string, property: string) =>
  style
    .split(/;\s*(?=[a-z-]+:)/)
    .find((part) => part.trim().startsWith(`${property}:`))
    ?.trim();

describe("the theme look of a reply", () => {
  it("paints a blue bubble in the theme's primary, with its ink", () => {
    const style = styleOf('<div style="background: #0a84ff; color: #fff">hi</div>', "hi");
    expect(declaration(style, "background-color")).toContain("var(--look-theme, var(--primary))");
    expect(declaration(style, "color")).toContain("var(--look-theme, var(--primary-foreground))");
  });

  it("turns a dark grey bubble into a raised glass surface, with light text", () => {
    const style = styleOf('<div style="background: #3a3a3c; color: #fff">hi</div>', "hi");
    expect(declaration(style, "background-color")).toContain("oklch(1 0 0 / 9%)");
    expect(declaration(style, "color")).toContain("var(--look-theme, inherit)");
  });

  it("keeps distinct dark elevation tiers for bezel, screen and bubble", () => {
    const bezel = styleOf('<div style="background: #111">bezel</div>', "bezel");
    const screen = styleOf('<div style="background: #1c1c1e">screen</div>', "screen");
    const bubble = styleOf('<div style="background: #3a3a3c">bubble</div>', "bubble");
    expect(declaration(bezel, "background-color")).toContain("oklch(0 0 0 / 48%)");
    expect(declaration(screen, "background-color")).toContain("oklch(0 0 0 / 28%)");
    expect(declaration(bubble, "background-color")).toContain("oklch(1 0 0 / 9%)");
  });

  it("turns dark text on a light surface into the theme's light text", () => {
    const style = styleOf('<div style="background: #ece5dd; color: #111">hi</div>', "hi");
    expect(declaration(style, "background-color")).toContain("oklch(1 0 0 / 13%)");
    expect(declaration(style, "color")).toContain("var(--look-theme, inherit)");
  });

  it("keeps green positive and purple violet distinct from primary blue", () => {
    expect(styleOf('<button style="background: #34c759">Accept</button>', "Accept")).toContain(
      "var(--look-theme, var(--positive))",
    );
    expect(styleOf('<button style="background: #a855f7">Magic</button>', "Magic")).toContain(
      "var(--look-theme, var(--accent-violet))",
    );
  });

  it("keeps a decline button red and a name label coloured", () => {
    expect(styleOf('<button style="background: #ff3b30">x</button>', "x")).toContain(
      "var(--look-theme, var(--destructive))",
    );
    expect(styleOf('<span style="color: #e91e63">Jess</span>', "Jess")).toContain(
      "var(--look-theme, color-mix(in oklab, var(--destructive) 75%, currentColor))",
    );
    expect(styleOf('<span style="color: #8e8e93">Read</span>', "Read")).toContain(
      "var(--look-theme, color-mix(in oklab, currentColor 65%, transparent))",
    );
  });

  it("keeps a faint blue tint faint, with the author's text", () => {
    const style = styleOf(
      '<div style="background: rgba(74, 144, 226, 0.2); color: #8ec5ff">x</div>',
      "x",
    );
    expect(declaration(style, "background-color")).toContain(
      "var(--look-theme, color-mix(in oklab, var(--primary) 20%, transparent))",
    );
    expect(declaration(style, "color")).not.toContain("--primary-foreground");
  });

  it("paints a mostly solid blue solid, so its ink stays readable", () => {
    const style = styleOf('<div style="background: rgba(74, 144, 226, 0.6)">x</div>', "x");
    expect(declaration(style, "background-color")).toContain("var(--look-theme, var(--primary))");
    expect(declaration(style, "color")).toContain("var(--look-theme, var(--primary-foreground))");
  });

  it("reads a deep purple backdrop as a dark surface, not a coloured one", () => {
    const style = styleOf('<div style="background: #3b2a5a; color: #fff">x</div>', "x");
    expect(declaration(style, "background-color")).toContain("oklch(1 0 0 / 9%)");
    expect(declaration(style, "color")).not.toContain("--primary-foreground");
  });

  it("recolours each stop of a gradient and keeps its shape", () => {
    const style = styleOf(
      '<div style="background: linear-gradient(160deg, #3b2a5a 0%, #000 100%)">x</div>',
      "x",
    );
    expect(declaration(style, "background-image")).toMatch(
      /var\(--look-theme, linear-gradient\(160deg, .+ 0%, oklch\(0 0 0 \/ 48%\) 100%\)\)/,
    );
  });

  it("follows the app's font and keeps the layout as written", () => {
    const style = styleOf(
      '<div style="font-family: Roboto; display: flex; border-radius: 18px; padding: 8px">x</div>',
      "x",
    );
    expect(declaration(style, "font-family")).toBe(
      "font-family: var(--look-theme, inherit) var(--look-written, Roboto)",
    );
    expect(style).toContain("display: flex");
    expect(style).toContain("border-radius: 18px");
  });

  it("keeps the author's colours for the written look", () => {
    const style = styleOf('<div style="background: #0a84ff; color: #fff">hi</div>', "hi");
    expect(declaration(style, "color")).toContain("var(--look-written, rgb(255, 255, 255))");
  });

  it("themes a style sheet too", () => {
    const root = document.createElement("div");
    root.innerHTML = render("<style>.a { background: #34c759; }</style>", "allowed").html;
    expect(root.querySelector("style")?.textContent).toContain(
      "var(--look-theme, var(--positive))",
    );
  });

  it("leaves a colour word or hex in an image URL alone", () => {
    const style = styleOf(
      '<div style="color: #fff; background-image: url(/bg/blue-sky.jpg), url(/a.svg#fff)">x</div>',
      "x",
    );
    expect(style).toContain("blue-sky.jpg");
    expect(style).toContain("a.svg#fff");
    expect(style).not.toContain("var(--primary)-sky");
    expect(declaration(style, "color")).not.toContain("--primary-foreground");
  });
});
