/** @vitest-environment jsdom */
import { describe, expect, it } from "vitest";
import { closeInternalStateOnBodyClick, render } from "./Prose.ts";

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

  it("keeps class rules and keyframes shared across messages while scoping ids per message", () => {
    const tabs = `<style>
@keyframes ring { 0% { opacity: 1; } 100% { opacity: 0.5; } }
.hud { border: 1px solid red; animation: ring 1s infinite; }
#t1:checked ~ .p1 { display: block; }
</style>
<input type="radio" id="t1" name="tabs" checked>
<label for="t1">Tab 1</label>
<div class="p1">Body</div>`;
    const rendered = render(tabs, "allowed", "m-4");
    const root = document.createElement("div");
    root.innerHTML = rendered.html;
    expect(rendered.rich).toBe(true);
    expect(rendered.scope).toBe("m-4");
    const css = root.querySelector("style")?.textContent ?? "";
    expect(css).toContain("@scope (.prose-chat)");
    expect(css).toContain("@keyframes custom-ring");
    expect(css).toContain("#custom-m-4-t1:checked ~ .custom-p1");
    expect(root.querySelector("input")?.id).toBe("custom-m-4-t1");
    expect(root.querySelector("input")?.getAttribute("name")).toBe("custom-m-4-tabs");
    expect(root.querySelector("label")?.getAttribute("for")).toBe("custom-m-4-t1");
  });

  it("leaves a standalone void tag like <hr> from swallowing following paragraphs", () => {
    const root = tree("Story.\n\n<hr>\n\nShe smiles.\n\n*Later* he left.");
    expect(root.querySelector("hr")).not.toBeNull();
    expect([...root.querySelectorAll("p")].map((p) => p.textContent)).toEqual([
      "Story.",
      "She smiles.",
      "Later he left.",
    ]);
    expect(root.querySelector("p em")?.textContent).toBe("Later");
  });

  it("keeps a block whole when its opening line ends with a self-closing child", () => {
    const root = tree(
      '<div class="phone"><img src="/a.png" />\n\n    <div class="screen">hi</div>\n</div>',
    );
    expect(root.querySelector("pre")).toBeNull();
    expect(root.querySelector(".custom-phone .custom-screen")?.textContent).toBe("hi");
  });

  it("renders inline Markdown inside HTML blocks and keeps indented details whole", () => {
    const html = `<details>
  <summary>Notes</summary>

    - **Hana** *nods* \`ok\`
</details>`;
    const root = tree(html);
    expect(root.querySelector("pre")).toBeNull();
    expect(root.querySelector("details strong")?.textContent).toBe("Hana");
    expect(root.querySelector("details em")?.textContent).toBe("nods");
    expect(root.querySelector("details code")?.textContent).toBe("ok");
  });

  it("does not rewrite literal asterisks in Markdown table cells or tight lists", () => {
    const root = tree("| Expr |\n| --- |\n| 2 * 3 * 4 |\n\n- \\*not italic\\*");
    expect(root.querySelector("td")?.textContent).toBe("2 * 3 * 4");
    expect(root.querySelector("td em")).toBeNull();
    expect(root.querySelector("li")?.textContent).toBe("*not italic*");
    expect(root.querySelector("li em")).toBeNull();
  });

  it("keeps safe inline SVG icons, rewrites url(#id) gradient refs, and strips scripts", () => {
    const root = document.createElement("div");
    root.innerHTML = render(
      '<svg viewBox="0 0 10 10"><defs><linearGradient id="g"><stop offset="0" stop-color="red"/></linearGradient></defs>' +
        '<rect width="10" height="10" fill="url(#g)" stroke="url(#g)"/><script>alert(1)</script></svg>' +
        '<a href="#top">Top</a>',
      "allowed",
      "m-4",
    ).html;
    expect(root.querySelector("linearGradient")?.id).toBe("custom-m-4-g");
    expect(root.querySelector("rect")?.getAttribute("fill")).toBe("url(#custom-m-4-g)");
    expect(root.querySelector("rect")?.getAttribute("stroke")).toBe("url(#custom-m-4-g)");
    expect(root.querySelector("a")?.getAttribute("href")).toBe("#custom-m-4-top");
    expect(root.querySelector("script")).toBeNull();
  });

  it("wraps tables, skips inch quotes, and still closes dialogue ending in a digit", () => {
    const root = tree(
      '| A | B |\n| - | - |\n| 1 | 2 |\n\nHeight: 5\'10" tall.\n\n"Meet me in room 204" she said. "Don\'t be late."',
    );
    expect(root.querySelector(".prose-table > table")).not.toBeNull();
    expect([...root.querySelectorAll("q")].map((q) => q.textContent)).toEqual([
      '"Meet me in room 204"',
      '"Don\'t be late."',
    ]);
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
  it("nests details with their summaries and formats leaf sections into structured rows", () => {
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
    expect(outer?.querySelectorAll(".custom-tracker-rows")).toHaveLength(4);
    expect(outer?.querySelector(".custom-tracker-record .custom-tracker-head")?.textContent).toBe(
      "Hana",
    );
    expect(outer?.querySelector(".custom-tracker-row .custom-tracker-chip")?.textContent).toBe(
      "BOND 0",
    );
  });

  it("keeps a made-up tag and breaks its lines like SillyTavern", () => {
    const note = tree("<note>First line\nSecond line</note>").querySelector("note");
    expect(note?.innerHTML).toMatch(/First line<br>\s*Second line/);
  });

  it("formats Chekhov's Gun bullets, agendas, and thoughts inside internal_states", () => {
    const root = tree(`<internal_states>
<details>
  <summary>🎬 INTERNAL STATES (Turn: 8)</summary>
  <details><summary>🔫 CHEKHOV'S GUN</summary>- <b>Active:</b> [BULLET: Secret one] (weight: 2, age: 7/12) [depends: hallway] [secret], [BULLET: Second one] (weight: 3) [loaded]<br>- <b>Locked:</b> [BULLET: Arrival] (LOCKED: T:var) — unlocked next turn<br>- <b>Fired:</b> [BULLET: Done] (FIRED)</details>
  <details><summary>🧠 INTERNAL THOUGHTS</summary>- <b>Caylee</b> | Internal Thoughts: Keep the secret.</details>
</details>
</internal_states>`);
    expect(
      [...root.querySelectorAll(".custom-tracker-group-label")].map((el) => el.textContent),
    ).toEqual(["Active", "Locked", "Fired"]);
    expect(root.querySelectorAll(".custom-tracker-item")).toHaveLength(4);
    expect(root.querySelector(".custom-tracker-secret")?.textContent).toBe("secret");
    expect(
      [...root.querySelectorAll(".custom-tracker-status")].map((el) => el.textContent),
    ).toEqual(["loaded", "LOCKED: T:var", "FIRED"]);
    expect(root.querySelector(".custom-tracker-quote")?.textContent).toBe("Keep the secret.");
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

  it("closes details inside internal_states by default", () => {
    const root = tree(
      "<internal_states>\n<details open>\n  <summary>State</summary>\n  <details open><summary>Bonds</summary>a</details>\n</details>\n</internal_states>",
    );
    const details = [...root.querySelectorAll("internal_states details")];
    expect(details).toHaveLength(2);
    expect(details.every((el) => !el.hasAttribute("open"))).toBe(true);
  });

  it("strips preset inline bars inside internal_states while keeping meter fill widths", () => {
    const root = tree(
      `<internal_states>
        <details style="border-left: 4px solid #cba6f7; background: rgba(20,20,30,0.4)">
          <summary style="background: linear-gradient(90deg, #313244, #1e1e2e); color: #cba6f7">State</summary>
          <div style="display:flex"><span style="color:#a6e3a1">BOND: 5</span><div style="height:14px"><div style="height:100%;width:25%"></div></div></div>
        </details>
      </internal_states>`,
    );
    expect(root.querySelector("internal_states details")?.hasAttribute("style")).toBe(false);
    expect(root.querySelector("internal_states summary")?.hasAttribute("style")).toBe(false);
    expect(root.querySelector(".prose-meter-row")).not.toBeNull();
    expect(root.querySelector(".prose-meter-track")).not.toBeNull();
    expect(root.querySelector(".prose-meter-fill")?.getAttribute("style")).toBe("width: 25%");
  });

  it("closes an open internal_states details toggle when clicking its inner body", () => {
    const root = tree(
      '<internal_states>\n<details>\n<summary>State</summary>\n<details><summary>Quests</summary><div>Main: Find Liam <a href="#x">link</a></div></details>\n</details>\n</internal_states>',
    );
    root.addEventListener("click", closeInternalStateOnBodyClick);
    const outer = root.querySelector<HTMLDetailsElement>("internal_states > details");
    const inner = root.querySelector<HTMLDetailsElement>("internal_states details details");
    const body = inner?.querySelector("div");
    const link = inner?.querySelector("a");
    if (!outer || !inner || !body || !link) {
      throw new Error("expected nested details");
    }
    outer.open = true;
    inner.open = true;

    link.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(inner.open).toBe(true);

    body.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(inner.open).toBe(false);
    expect(outer.open).toBe(true);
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
