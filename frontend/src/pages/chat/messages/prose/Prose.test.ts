/** @vitest-environment jsdom */
import { describe, expect, it } from "vitest";
import { toHtml } from "./Prose.ts";

const tracker = `[ 🕰️ Time 3:45 PM | 🗓️ Day #1 | 📍 Apartment - Living Room | ☀️ Clear, 28°C ]

Hana snorted, the sound flat and theatrical.

<salmon>"Oh, sure. Blame me."</salmon> She dropped her arms and turned on the mat. <salmon>"Hina told you."</salmon>

<!-- GFX_START -->
<internal_states>
<details>
  <summary>🎬 INTERNAL STATES (Turn: 1) </summary>
  
  <details>
    <summary>👤 NPC AGENDAS</summary>
    - <b>Hana</b> | Agenda: Yoga session | (Step 1/3)
  </details>

<details><summary>💚 BONDS</summary><br>- <b>Hana</b> ↔ <b>David</b> | BOND: 0<br></details>

  <details>
    <summary>📜 QUESTS</summary>
    - <b>Main:</b> None<br>
    - <b>Side:</b> None
  </details>

  <details><summary>🔫 CHEKHOV'S GUN</summary>- <b>Active:</b> None<br>- <b>Fired:</b> None</details>

</details>
</internal_states>
<!-- GFX_END -->
`;

const render = (text: string) => {
  const root = document.createElement("div");
  root.innerHTML = toHtml(text);
  return root;
};

describe("toHtml", () => {
  it("wraps speech in q and actions in em", () => {
    expect(toHtml('*She smiles.* "Hello there."')).toBe(
      '<p><em>She smiles.</em> <q>"Hello there."</q></p>\n',
    );
  });

  it("keeps a quote open across emphasis and closes one left open", () => {
    expect(toHtml('"Wait, *please*, stay')).toBe('<p><q>"Wait, <em>please</em>, stay</q></p>\n');
  });

  it("drops scripts, handlers and media", () => {
    const html = toHtml(
      '<img src=x onerror="alert(1)"> <script>alert(1)</script> <b onclick="alert(1)">b</b>',
    );
    expect(html).not.toContain("<img");
    expect(html).not.toContain("<script");
    expect(html).not.toContain("onclick");
    expect(html).toContain("<b>b</b>");
  });

  it("drops style sheets, which would restyle the whole app", () => {
    expect(toHtml("<style>body { display: none }</style>hi")).not.toContain("<style");
  });

  it("renames an author's classes so the app's own CSS cannot apply", () => {
    const link = render(
      '<a href="https://evil.example" class="fixed inset-0 z-20">x</a>',
    ).querySelector("a");
    expect(link?.className).toBe("custom-fixed custom-inset-0 custom-z-20");
  });

  it("renames classes split by any whitespace, not only spaces", () => {
    const links = render(
      '<a class="x\tfixed\ninset-0">a</a><a class="y&#9;fixed&#12;z-20">b</a>',
    ).querySelectorAll("a");
    for (const link of links) {
      expect([...link.classList].every((name) => name.startsWith("custom-"))).toBe(true);
    }
  });

  it("keeps the language class markdown-it gives a code fence", () => {
    expect(render("```js\nx\n```").querySelector("code")?.className).toBe("language-js");
  });

  it("survives a form whose control shadows toString", () => {
    Object.defineProperty(HTMLFormElement.prototype, "toString", {
      value: document.createElement("input"),
      configurable: true,
    });
    try {
      expect(() => toHtml('<form><input name="toString"></form><salmon>a</salmon>')).not.toThrow();
    } finally {
      Reflect.deleteProperty(HTMLFormElement.prototype, "toString");
    }
  });

  it("hides HTML comments", () => {
    expect(render(tracker).innerHTML).not.toContain("GFX_START");
  });

  it("nests details with their summaries", () => {
    const root = render(tracker);
    const outer = root.querySelector("internal_states > details");
    expect(outer?.querySelector(":scope > summary")?.textContent).toContain("INTERNAL STATES");
    const inner = [...(outer?.querySelectorAll(":scope > details > summary") ?? [])];
    expect(inner.map((summary) => summary.textContent)).toEqual([
      "👤 NPC AGENDAS",
      "💚 BONDS",
      "📜 QUESTS",
      "🔫 CHEKHOV'S GUN",
    ]);
    expect(outer?.querySelectorAll("b")).toHaveLength(7);
  });

  it("keeps a made-up tag and breaks its lines like SillyTavern", () => {
    const quests = [...render(tracker).querySelectorAll("summary")].find((summary) =>
      summary.textContent.includes("QUESTS"),
    )?.parentElement;
    expect(quests?.innerHTML).toMatch(/<br>\s*- <b>Side:<\/b>/);
  });

  it("colours the text of a tag named after a CSS colour", () => {
    const salmon = render(tracker).querySelector("salmon");
    expect(salmon?.getAttribute("style")).toBe("color: salmon");
    expect(salmon?.innerHTML).toBe('<q>"Oh, sure. Blame me."</q>');
  });

  it("leaves other made-up tags uncoloured", () => {
    expect(render("<thoughts>hm</thoughts>").querySelector("thoughts")?.hasAttribute("style")).toBe(
      false,
    );
  });

  it("keeps the colour of a font tag and the open state of details", () => {
    const root = render('<font color="red">x</font><details open><summary>s</summary>y</details>');
    expect(root.querySelector("font")?.getAttribute("color")).toBe("red");
    expect(root.querySelector("details")?.hasAttribute("open")).toBe(true);
  });

  it("still renders Markdown next to HTML", () => {
    expect(toHtml("**bold** and <b>bold</b>")).toBe(
      "<p><strong>bold</strong> and <b>bold</b></p>\n",
    );
  });
});

describe("tag names with underscores", () => {
  it("are kept as HTML, but shown as text in code", () => {
    expect(toHtml("<a_b>x</a_b> `<c_d>`")).toBe("<p><a_b>x</a_b> <code>&lt;c_d&gt;</code></p>\n");
  });
});
