/** @vitest-environment jsdom */
import { describe, expect, it } from "vitest";
import { render } from "../Prose.ts";

/** A reply from a preset that colours each speaker and marks how they speak. */
const frankie = `[ 🕰 2:00 AM | 🗓 Day 2 - Sunday, July 13, 2025 AD | 📍 I-75 Southbound - Tour Bus Rear Lounge | 🌙 Clear, 24°C ]

The tour bus barrels down I-75 through the dark.

The lounge door clicks shut behind you. Frankie doesn't move her legs an inch.

<orange:measured>"Wrong end of the bus, headliner."</orange:measured>

She lets the word sit.

<orange:shout>"You went ten minutes over your set time tonight just to screw our soundcheck."</orange:shout> Her eyes drop for half a second. <orange:measured>"Don't think I didn't notice."</orange:measured>

<orange:whisper>"Get out of my way."</orange:whisper>`;

const tree = (text: string) => {
  const root = document.createElement("div");
  root.innerHTML = render(text, "allowed").html;
  return root;
};

const spoken = (root: Element, tag: string) =>
  [...root.querySelectorAll("*")].filter((element) => element.localName === tag);

describe("a colour tag with a variant", () => {
  it("is a tag, not text", () => {
    const root = tree(frankie);
    expect(root.textContent).not.toContain("<orange");
    expect(spoken(root, "orange:measured")).toHaveLength(2);
    expect(spoken(root, "orange:shout")).toHaveLength(1);
  });

  it("colours the speech and keeps the dialogue marked", () => {
    const [line] = spoken(tree(frankie), "orange:measured");
    expect(line?.getAttribute("style")).toBe("color: orange");
    expect(line?.querySelector("q")?.textContent).toBe('"Wrong end of the bus, headliner."');
  });

  it("makes a shout bold and a whisper italic", () => {
    const root = tree(frankie);
    expect(spoken(root, "orange:shout")[0]?.getAttribute("style")).toBe(
      "color: orange; font-weight: 700",
    );
    expect(spoken(root, "orange:whisper")[0]?.getAttribute("style")).toContain(
      "font-style: italic",
    );
  });

  it("keeps the rest of the reply as it was", () => {
    const paragraphs = [...tree(frankie).querySelectorAll("p")].map((p) => p.textContent);
    expect(paragraphs[0]).toBe(
      "[ 🕰 2:00 AM | 🗓 Day 2 - Sunday, July 13, 2025 AD | 📍 I-75 Southbound - Tour Bus Rear Lounge | 🌙 Clear, 24°C ]",
    );
    expect(paragraphs).toContain("She lets the word sit.");
    expect(paragraphs).toHaveLength(7);
  });

  it("keeps the colour the preset gave, not the theme's", () => {
    expect(render("<orange>hi</orange>", "allowed").html).toBe(
      '<p><orange style="color: orange">hi</orange></p>\n',
    );
  });

  it("leaves autolinks alone", () => {
    const root = tree("<https://example.com/a> and <mailto:a@example.com>");
    expect([...root.querySelectorAll("a")].map((a) => a.getAttribute("href"))).toEqual([
      "https://example.com/a",
      "mailto:a@example.com",
    ]);
  });

  it("reads an unclosed name with a colon as a link, not a tag", () => {
    const root = tree("call <skype:echo123> later");
    expect(spoken(root, "skype:echo123")).toHaveLength(0);
    expect(root.querySelector("a")?.textContent).toBe("skype:echo123");
  });
});
