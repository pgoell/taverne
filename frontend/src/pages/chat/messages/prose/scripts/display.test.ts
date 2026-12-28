/** @vitest-environment jsdom */
import { describe, expect, it } from "vitest";
import { render } from "../Prose.ts";
import { type DisplayScript, depthsOf, regexProblem, display as through } from "./display.ts";

interface Shown {
  readonly placement: 1 | 2 | 6;
  readonly depth: number | undefined;
  readonly char: string;
  readonly user: string;
}

const display = (text: string, scripts: ReadonlyArray<DisplayScript>, shown: Shown) =>
  through(text, { scripts, char: shown.char, user: shown.user }, shown);

const script = (
  find: string,
  replace: string,
  more: Partial<DisplayScript> = {},
): DisplayScript => ({
  find,
  replace,
  trim: [],
  placement: [2],
  substitute: "none",
  ...more,
});

/** Display scripts such as a preset ships to style its `<colour:tone>` speech tags. */
const tones = [
  script(
    String.raw`/<(\w+):shout>([\s\S]*?)<\/\1:shout>/g`,
    '<span style="color: $1; font-size: 1.2em; font-weight: 800; text-transform: uppercase">$2</span>',
  ),
  script(
    String.raw`/<(\w+):whisper>([\s\S]*?)<\/\1:whisper>/g`,
    '<span style="color: $1; font-size: 0.85em; font-style: italic; opacity: 0.8">$2</span>',
  ),
  script(String.raw`/<(\w+):(\w+)>([\s\S]*?)<\/\1:\2>/g`, '<span style="color: $1">$3</span>'),
];

const reply = `<orange:shout>"Get off my bus."</orange:shout> She turns away. <orange:whisper>"Please."</orange:whisper> <orange:measured>"Fine."</orange:measured>`;

const answer: Shown = { placement: 2, depth: 0, char: "Frankie", user: "Dana" };

const shownTree = (text: string) => {
  const root = document.createElement("div");
  root.innerHTML = render(text, "allowed").html;
  return root;
};

describe("display scripts", () => {
  it("turn each tone into its own style before the message renders", () => {
    const spans = [...shownTree(display(reply, tones, answer)).querySelectorAll("span")];
    const style = (text: string) =>
      spans.find((span) => span.textContent === text)?.getAttribute("style") ?? "";

    expect(style('"Get off my bus."')).toContain("font-size: 1.2em");
    expect(style('"Get off my bus."')).toContain("text-transform: uppercase");
    expect(style('"Please."')).toContain("font-size: 0.85em");
    expect(style('"Please."')).toContain("font-style: italic");
    expect(style('"Fine."')).toContain("orange");
    expect(shownTree(display(reply, tones, answer)).textContent).not.toContain("<orange");
  });

  it("run only where they are placed and within their depths", () => {
    const shout = script("/shout/g", "SHOUT", { placement: [2], max_depth: 1 });
    expect(display("shout", [shout], answer)).toBe("SHOUT");
    expect(display("shout", [shout], { ...answer, placement: 1 })).toBe("shout");
    expect(display("shout", [shout], { ...answer, depth: 2 })).toBe("shout");
    expect(display("shout", [script("/shout/g", "x", { min_depth: 1 })], answer)).toBe("shout");
    expect(display("shout", [shout], { ...answer, depth: undefined })).toBe("SHOUT");
  });

  it("count depth over the messages that are not hidden", () => {
    const lastOnly = script("/panel/g", "PANEL", { max_depth: 0 });
    const depths = depthsOf([false, false, true], 0);
    expect(depths).toEqual([1, 0, undefined]);
    const shown = depths.map((depth) => display("panel", [lastOnly], { ...answer, depth }));
    expect(shown).toEqual(["panel", "PANEL", "PANEL"]);
    expect(depthsOf([false, true], 3)).toEqual([3, undefined]);
  });

  it("fill groups less their trim strings, {{match}} and names", () => {
    const quote = script(`/"(?<said>[^"]+)"/g`, "{{char}} to {{user}}: <$<said>> [{{match}}]", {
      trim: ["!"],
    });
    expect(display('"Hey!"', [quote], answer)).toBe('Frankie to Dana: <Hey> ["Hey"]');
  });

  it("find names in a pattern, escaped when asked", () => {
    const named = script("/{{char}}/g", "her", { substitute: "escaped" });
    expect(display("Frankie. Frankiex", [named], { ...answer, char: "Frankie." })).toBe(
      "her Frankiex",
    );
    expect(display("Frankie!", [script("/{{char}}!/", "her", { substitute: "raw" })], answer)).toBe(
      "her",
    );
  });

  it("leave the text alone when a pattern does not compile", () => {
    expect(display("text", [script("/(/g", "x")], answer)).toBe("text");
  });

  it("reports a problem when a display script regex does not compile", () => {
    expect(regexProblem("/(/g")).toBeDefined();
    expect(regexProblem("")).toBe("Empty pattern");
    expect(regexProblem("/hello/g")).toBeUndefined();
  });

  it("read a bare pattern and one whose flags are not flags as the whole text", () => {
    expect(display("a.b a.b", [script("a.b", "x")], answer)).toBe("x a.b");
    expect(display("/a/q", [script("/a/q", "x")], answer)).toBe("x");
  });
});
