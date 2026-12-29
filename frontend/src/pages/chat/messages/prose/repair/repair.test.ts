/** @vitest-environment jsdom */
import { describe, expect, it } from "vitest";
import { render } from "../Prose.ts";
import { closeInternalStates, repairProse } from "./repair.ts";

const tree = (text: string, streaming = false) => {
  const root = document.createElement("div");
  root.innerHTML = render(text, "allowed", "", streaming).html;
  return root;
};

describe("colour and speech tag repairs", () => {
  it("closes an unclosed colour tag right after its dialogue quote", () => {
    const input = '<salmon>"Oh, sure. Blame me." She dropped her arms and turned.';
    expect(repairProse(input)).toBe(
      '<salmon>"Oh, sure. Blame me."</salmon> She dropped her arms and turned.',
    );
    const root = tree(input);
    expect(root.querySelector("salmon")?.textContent).toBe('"Oh, sure. Blame me."');
    expect(root.querySelector("p")?.textContent).toBe(
      '"Oh, sure. Blame me." She dropped her arms and turned.',
    );
  });

  it("closes the first colour tag before a second colour tag in the same paragraph", () => {
    const input = '<salmon>"Oh, sure." She dropped her arms. <salmon>"Hina told you."</salmon>';
    expect(repairProse(input)).toBe(
      '<salmon>"Oh, sure."</salmon> She dropped her arms. <salmon>"Hina told you."</salmon>',
    );
  });

  it("closes a colour tag before a different speaker's colour tag", () => {
    const input = '<salmon>"Wait." <blue>"No."</blue>';
    expect(repairProse(input)).toBe('<salmon>"Wait."</salmon> <blue>"No."</blue>');
  });

  it("rewrites a repeated opener used as a closer", () => {
    expect(repairProse('<salmon>"Hi."<salmon> She turned.')).toBe(
      '<salmon>"Hi."</salmon> She turned.',
    );
    expect(repairProse('<orange:shout>"Stop!"<orange:shout>')).toBe(
      '<orange:shout>"Stop!"</orange:shout>',
    );
  });

  it("fixes mismatched variant, colour, and shorthand closers", () => {
    expect(repairProse('<orange:shout>"Get out!"</orange>')).toBe(
      '<orange:shout>"Get out!"</orange:shout>',
    );
    expect(repairProse('<orange:shout>"Get out!"</orange:measured>')).toBe(
      '<orange:shout>"Get out!"</orange:shout>',
    );
    expect(repairProse('<orange:shout>"Get out!"</>')).toBe(
      '<orange:shout>"Get out!"</orange:shout>',
    );
    expect(repairProse('<salmon>"Hey."</red>')).toBe('<salmon>"Hey."</salmon>');
  });

  it("normalizes stray spaces and truncated closers on colour tags", () => {
    expect(repairProse('< orange : shout >"Hey!"</ orange >')).toBe(
      '<orange:shout>"Hey!"</orange:shout>',
    );
    expect(repairProse('<salmon>"Hey."</salmon')).toBe('<salmon>"Hey."</salmon>');
  });

  it("wraps preceding speech for an orphan colour closer and preserves unmatched closers", () => {
    expect(repairProse('She sighed. "Fine."</salmon>')).toBe(
      'She sighed. <salmon>"Fine."</salmon>',
    );
    expect(repairProse("</salmon>She walked away.")).toBe("</salmon>She walked away.");
    expect(repairProse("First.\n\nSecond.</salmon>")).toBe("First.\n\nSecond.</salmon>");
  });

  it("keeps non-colour font closers intact", () => {
    const input = '<font face="Georgia">She smiled.</font> Then left.';
    expect(repairProse(input)).toBe(input);
  });

  it("closes an unclosed inline font colour speech tag after its quote", () => {
    const input = '<font color="salmon">"Hey." She walked away.';
    expect(repairProse(input)).toBe('<font color="salmon">"Hey."</font> She walked away.');
  });

  it("keeps multiple quoted sentences inside one properly closed colour tag", () => {
    const input = '<salmon>"First." "Second."</salmon>';
    expect(repairProse(input)).toBe(input);
  });

  it("leaves an in-progress streaming colour tag open while still inside speech", () => {
    const input = 'She says <orange:shout>"Get out';
    expect(repairProse(input, true)).toBe(input);
    const root = tree(input, true);
    expect([...root.querySelectorAll("*")].some((el) => el.localName === "orange:shout")).toBe(
      true,
    );
  });

  it("still closes an unclosed colour tag mid-stream once narration resumes", () => {
    const input = '<salmon>"Hey." She walked';
    expect(repairProse(input, true)).toBe('<salmon>"Hey."</salmon> She walked');
  });
});

describe("dialogue quote repairs", () => {
  it("prevents curly quotes with a missing closer from inverting later speech", () => {
    const root = tree("“Hey there. She walked over. “How are you?”");
    const quotes = [...root.querySelectorAll("q")].map((q) => q.textContent);
    expect(quotes).toEqual(["“Hey there. She walked over. ", "“How are you?”"]);
  });

  it("does not open a quote on a stray closing curly quote", () => {
    const root = tree("Hey there.” She turned.");
    expect(root.querySelector("q")).toBeNull();
  });

  it("collapses doubled straight quotes", () => {
    expect(repairProse('""Hello."" She smiled.')).toBe('"Hello." She smiled.');
  });

  it("prepends a missing opening quote when a line opens with unquoted speech", () => {
    expect(repairProse('Hey there." She turned.')).toBe('"Hey there." She turned.');
    expect(repairProse('<salmon>Hey there." She turned.')).toBe(
      '<salmon>"Hey there."</salmon> She turned.',
    );
  });
});

describe("Markdown emphasis and fence repairs", () => {
  it("trims padded bold and italic markers without touching math or bullet lists", () => {
    expect(repairProse("* She sighs. *")).toBe("*She sighs.*");
    expect(repairProse("** bold text **")).toBe("**bold text**");
    expect(repairProse("2 * 3 * 4")).toBe("2 * 3 * 4");
    expect(repairProse("* first item\n* second item")).toBe("* first item\n* second item");
  });

  it("balances mismatched bold/italic asterisk counts", () => {
    expect(repairProse("**She glared at him.*")).toBe("**She glared at him.**");
    expect(repairProse("*She glared at him.**")).toBe("*She glared at him.*");
    expect(tree("**She glared at him.*").querySelector("strong")?.textContent).toBe(
      "She glared at him.",
    );
    expect(tree("*She glared at him.**").querySelector("em")?.textContent).toBe(
      "She glared at him.",
    );
  });

  it("separates punctuation-flanking closing asterisk stuck to a following word", () => {
    expect(repairProse('*"Hello!"*she said')).toBe('*"Hello!"* she said');
    expect(tree('*"Hello!"*she said').querySelector("em")?.textContent).toBe('"Hello!"');
  });

  it("closes a leading unclosed italic action before dialogue", () => {
    expect(repairProse('*She glances over her shoulder. "Are you coming?"')).toBe(
      '*She glances over her shoulder.* "Are you coming?"',
    );
    expect(repairProse('*She glances over. <salmon>"Coming?"</salmon>')).toBe(
      '*She glances over.* <salmon>"Coming?"</salmon>',
    );
  });

  it("unwraps a reply wrapped whole in a markdown code fence", () => {
    expect(repairProse('```markdown\n*She smiles.* "Hi."\n```')).toBe('*She smiles.* "Hi."');
  });

  it("leaves html code fences and fenced/inline code untouched", () => {
    const htmlFence = '```html\n<salmon>"Hi."</red>\n```';
    expect(repairProse(htmlFence)).toBe(htmlFence);
    expect(repairProse('Use `<salmon>"Hi."` as a tag.')).toBe('Use `<salmon>"Hi."` as a tag.');
  });

  it("closes an unclosed fenced code block once finished", () => {
    expect(repairProse("```js\nconst x = 1;")).toBe("```js\nconst x = 1;\n```");
    expect(repairProse("```js\nconst x = 1;", true)).toBe("```js\nconst x = 1;");
  });
});

describe("HTML block, comment, style, and tracker repairs", () => {
  it("closes an unclosed HTML comment at end of line so following prose survives", () => {
    const root = tree("<!-- GFX_START\nShe smiled and waved.");
    expect(root.textContent).toContain("She smiled and waved.");
  });

  it("closes an unclosed style block after its last rule so prose stays visible", () => {
    const root = tree("<style>.a { color: red; }\n\nShe smiled.");
    expect(root.querySelector("style")).not.toBeNull();
    expect(root.textContent).toContain("She smiled.");
  });

  it("drops an empty unclosed style tag so prose is not swallowed", () => {
    const root = tree("<style>She smiled.");
    expect(root.textContent).toContain("She smiled.");
  });

  it("closes an unclosed summary inside details", () => {
    const root = tree("<details>\n<summary>Notes\n- item one\n</details>");
    expect(root.querySelector("summary")?.textContent).toBe("Notes");
    expect(root.querySelector("details")?.textContent).toContain("item one");
  });

  it("closes a missing quote on an HTML attribute before dialogue", () => {
    const input = '<span style="color: orange>"Hi!"</span>';
    expect(repairProse(input)).toBe('<span style="color: orange">"Hi!"</span>');
    expect(tree(input).querySelector("span")?.textContent).toBe('"Hi!"');
  });

  it("unescapes accidentally escaped colour and tracker tags outside code", () => {
    expect(repairProse('&lt;salmon&gt;"Hi."&lt;/salmon&gt;')).toBe('<salmon>"Hi."</salmon>');
    expect(repairProse('\\<salmon\\>"Hi."\\</salmon\\>')).toBe('<salmon>"Hi."</salmon>');
    expect(repairProse("`&lt;salmon&gt;`")).toBe("`&lt;salmon&gt;`");
  });

  it("keeps CSS inside style blocks untouched by emphasis or quote repairs", () => {
    const css = '<style>.a::before { content: ""; } * { margin: 0; }</style>';
    expect(repairProse(css)).toBe(css);
  });

  it("lets prose after an unclosed div still render as Markdown paragraphs", () => {
    const root = tree('<div class="note">Status: OK\n\n*She closed it.* "Let\'s go."');
    expect(root.querySelector("p em")?.textContent).toBe("She closed it.");
    expect(root.querySelector("p q")?.textContent).toBe('"Let\'s go."');
  });

  it("closes unclosed trailing details and internal_states in proper nesting order", () => {
    const input = "<internal_states>\n<details>\n<summary>Turn 1</summary>\n- ok";
    expect(repairProse(input)).toBe(`${input}\n</details>\n</internal_states>`);
    expect(closeInternalStates("<internal_states>\nbody")).toBe(
      "<internal_states>\nbody\n</internal_states>",
    );
    expect(closeInternalStates("<internal_states>\nbody", true)).toBe("<internal_states>\nbody");
  });

  it("keeps details intact when wrapping a fenced code block or style sheet", () => {
    const withFence = "<details>\n<summary>Code</summary>\n\n```js\nx\n```\n\n</details>";
    expect(repairProse(withFence)).toBe(withFence);
    const withStyle =
      "<details>\n<summary>S</summary>\n<style>.a{color:red}</style>\nBody\n</details>";
    expect(repairProse(withStyle)).toBe(withStyle);
    const unclosedWithFence = "<details>\n<summary>Code</summary>\n\n```js\nx\n```";
    expect(repairProse(unclosedWithFence)).toBe(`${unclosedWithFence}\n</details>`);
  });

  it("promotes a finished scene bar even when its trailing bracket is missing", () => {
    const root = tree("[ 🕰️ 2:14 PM | 📍 Apartment\n\nShe looked around.");
    const items = [...root.querySelectorAll(".prose-scene-bar .prose-scene-item")].map(
      (item) => item.textContent,
    );
    expect(items).toEqual(["🕰️ 2:14 PM", "📍 Apartment"]);
    const streaming = tree("[ 🕰️ 2:14 PM | 📍 Apartment", true);
    expect(streaming.querySelector(".prose-scene-bar")).toBeNull();
  });
});
