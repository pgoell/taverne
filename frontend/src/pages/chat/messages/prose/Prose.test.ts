/** @vitest-environment jsdom */
import { describe, expect, it } from "vitest";
import { render } from "./Prose.ts";

/** jsdom serves the page from here, so this origin is the page's own. */
const here = "http://localhost:3000";

const allowed = (text: string) => render(text, "allowed");
const blocked = (text: string) => render(text, "blocked");

/** The rendered message as a tree, for what is easier asked of nodes than of text. */
const tree = (text: string, policy: "allowed" | "blocked" = "allowed") => {
  const root = document.createElement("div");
  root.innerHTML = render(text, policy).html;
  return root;
};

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

describe("render", () => {
  it("hands back the same result for text it rendered before", () => {
    const text = '*She smiles.* "Again?" <img src="https://example.com/a.png">';
    expect(allowed(text)).toBe(allowed(text));
    expect(blocked(text)).toBe(blocked(text));
    expect(blocked(text)).not.toBe(allowed(text));
    expect(blocked(text).blocked).toBe(true);
    expect(allowed(text).blocked).toBe(false);
  });

  it("wraps speech in q and actions in em", () => {
    expect(allowed('*She smiles.* "Hello there."').html).toBe(
      '<p><em>She smiles.</em> <q>"Hello there."</q></p>\n',
    );
  });

  it("keeps a quote open across emphasis and closes one left open", () => {
    expect(allowed('"Wait, *please*, stay').html).toBe(
      '<p><q>"Wait, <em>please</em>, stay</q></p>\n',
    );
  });

  it("drops script, iframe, object and event handlers", () => {
    const { html } = allowed(
      '<script>alert(1)</script><iframe src="/x"></iframe><object data="/x"></object>' +
        '<img src="/picture.png" onerror="alert(1)">',
    );
    expect(html).not.toContain("<script");
    expect(html).not.toContain("<iframe");
    expect(html).not.toContain("<object");
    expect(html).not.toContain("onerror");
    expect(html).toContain('<img src="/picture.png">');
  });

  it("drops a handler from a tag it keeps", () => {
    const { html } = allowed('<b onclick="alert(1)">b</b>');
    expect(html).not.toContain("onclick");
    expect(html).toContain("<b>b</b>");
  });

  it("keeps a style sheet inside the message, so it cannot restyle the app", () => {
    const sheet = tree("<style>body { display: none }</style>hi").querySelector("style");
    expect(sheet?.textContent).toMatch(
      /^@scope \(\.prose-chat\) \{\s*body \{ display: none; \}\s*\}$/,
    );
  });

  it("still renders Markdown next to HTML", () => {
    expect(allowed("**bold** and <b>bold</b>").html).toBe(
      "<p><strong>bold</strong> and <b>bold</b></p>\n",
    );
  });

  it("survives a form whose control shadows toString", () => {
    Object.defineProperty(HTMLFormElement.prototype, "toString", {
      value: document.createElement("input"),
      configurable: true,
    });
    try {
      expect(() => allowed('<form><input name="toString"></form><salmon>a</salmon>')).not.toThrow();
    } finally {
      Reflect.deleteProperty(HTMLFormElement.prototype, "toString");
    }
  });

  it("hides HTML comments", () => {
    expect(tree(tracker).innerHTML).not.toContain("GFX_START");
  });
});

describe("the classes a message writes", () => {
  it("renames an author's classes so the app's own CSS cannot apply", () => {
    const link = tree(
      '<a href="https://evil.example" class="fixed inset-0 z-20">x</a>',
    ).querySelector("a");
    expect(link?.className).toBe("custom-fixed custom-inset-0 custom-z-20");
  });

  it("renames classes split by any whitespace, not only spaces", () => {
    const links = tree(
      '<a class="x\tfixed\ninset-0">a</a><a class="y&#9;fixed&#12;z-20">b</a>',
    ).querySelectorAll("a");
    for (const link of links) {
      expect([...link.classList].every((name) => name.startsWith("custom-"))).toBe(true);
    }
  });

  it("keeps the language class markdown-it gives a code fence", () => {
    expect(tree("```js\nx\n```").querySelector("code")?.className).toBe("language-js");
  });
});

describe("the tags a model makes up", () => {
  it("nests details with their summaries", () => {
    const root = tree(tracker);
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
    const quests = [...tree(tracker).querySelectorAll("summary")].find((summary) =>
      summary.textContent.includes("QUESTS"),
    )?.parentElement;
    expect(quests?.innerHTML).toMatch(/<br>\s*- <b>Side:<\/b>/);
  });

  it("colours the text of a tag named after a CSS colour", () => {
    const salmon = tree(tracker).querySelector("salmon");
    expect(salmon?.getAttribute("style")).toBe("color: salmon");
    expect(salmon?.innerHTML).toBe('<q>"Oh, sure. Blame me."</q>');
  });

  it("leaves other made-up tags uncoloured", () => {
    expect(tree("<thoughts>hm</thoughts>").querySelector("thoughts")?.hasAttribute("style")).toBe(
      false,
    );
  });

  it("keeps the colour of a font tag and the open state of details", () => {
    const root = tree('<font color="red">x</font><details open><summary>s</summary>y</details>');
    expect(root.querySelector("font")?.getAttribute("color")).toBe("red");
    expect(root.querySelector("details")?.hasAttribute("open")).toBe(true);
  });

  it("are kept as HTML, but shown as text in code", () => {
    expect(allowed("<a_b>x</a_b> `<c_d>`").html).toBe(
      "<p><a_b>x</a_b> <code>&lt;c_d&gt;</code></p>\n",
    );
  });
});

describe("media the policy allows", () => {
  it("renders a markdown image", () => {
    expect(allowed("![a moon](/pictures/moon.png)").html).toContain(
      '<img src="/pictures/moon.png" alt="a moon">',
    );
  });

  it("renders audio and video with their sources", () => {
    const { html, blocked: held } = allowed(
      '<video controls><source src="https://example.com/clip.mp4" type="video/mp4"></video>' +
        '<audio controls src="https://example.com/song.ogg"></audio>',
    );
    expect(html).toContain('<source src="https://example.com/clip.mp4" type="video/mp4">');
    expect(html).toContain('src="https://example.com/song.ogg"');
    expect(held).toBe(false);
  });

  it("keeps a picture carried inline", () => {
    const inline = "data:image/gif;base64,R0lGODlhAQABAAAAACw=";
    expect(allowed(`![dot](${inline})`).html).toContain(`src="${inline}"`);
  });
});

describe("media the policy blocks", () => {
  it("leaves a note where an external image was", () => {
    const { html, blocked: held } = blocked('<img src="https://example.com/moon.png">');
    expect(held).toBe(true);
    expect(html).not.toContain("<img");
    expect(html).toContain('<span class="media-blocked">External media blocked</span>');
  });

  it("blocks a markdown image from another origin", () => {
    const { html, blocked: held } = blocked("![moon](https://example.com/moon.png)");
    expect(held).toBe(true);
    expect(html).not.toContain("example.com");
  });

  it("blocks a protocol-relative URL, as SillyTavern does", () => {
    expect(blocked('<img src="//example.com/moon.png">').blocked).toBe(true);
  });

  it("takes the player with a blocked source, so no empty player is left", () => {
    const { html, blocked: held } = blocked(
      '<video controls><source src="https://example.com/a.mp4"><source src="https://example.com/b.mp4"></video>',
    );
    expect(held).toBe(true);
    expect(html).not.toContain("<video");
    expect(html.match(/media-blocked/g)).toHaveLength(1);
  });

  it("lets a relative and a same-origin URL through", () => {
    expect(blocked('<img src="/user/images/moon.png">').blocked).toBe(false);
    expect(blocked(`<img src="${here}/user/images/moon.png">`).blocked).toBe(false);
    expect(blocked("![dot](data:image/gif;base64,R0lGODlhAQABAAAAACw=)").blocked).toBe(false);
  });

  it("does not read a user in the authority as this origin", () => {
    expect(blocked(`<img src="https://example.com@${here.slice(7)}/moon.png">`).blocked).toBe(true);
  });

  it("holds one inside a made-up tag, which a preset may wrap anything in", () => {
    const root = tree(
      '<internal_states><img src="https://example.com/moon.png"></internal_states>',
      "blocked",
    );
    expect(root.querySelector("internal_states > .media-blocked")).not.toBeNull();
    expect(root.querySelector("img")).toBeNull();
  });
});

describe("a src no policy allows", () => {
  it("drops javascript: and a data URL that is no picture", () => {
    for (const src of [
      "javascript:alert(1)",
      "data:text/html;base64,PHNjcmlwdD4=",
      "vbscript:alert(1)",
    ]) {
      const { html } = allowed(`<img src="${src}">`);
      expect(html, src).not.toContain(src);
      expect(html, src).not.toContain("media-blocked");
      expect(html, src).not.toContain("<img");
    }
  });

  it("keeps src off every other tag", () => {
    expect(allowed('<p src="/x.png">hello</p>').html).toBe("<p>hello</p>");
  });

  it("cannot claim media was blocked when none was", () => {
    const { html, blocked: held } = allowed(
      '<span class="media-blocked">External media blocked</span>',
    );
    expect(held).toBe(false);
    expect(html).toContain('class="custom-media-blocked"');
    expect(html).not.toContain('class="media-blocked"');
  });

  it("drops srcset and poster, which name a URL of their own", () => {
    const { html } = allowed(
      '<img src="/a.png" srcset="https://example.com/b.png 2x">' +
        '<video src="/a.mp4" poster="https://example.com/p.png"></video>',
    );
    expect(html).not.toContain("srcset");
    expect(html).not.toContain("poster");
    expect(html).not.toContain("example.com");
  });
});
