/** @vitest-environment jsdom */
import { describe, expect, it } from "vitest";
import { render } from "../Prose.ts";

const tree = (text: string, policy: "allowed" | "blocked" = "allowed") => {
  const root = document.createElement("div");
  root.innerHTML = render(text, policy).html;
  return root;
};

const sheet = (text: string, policy: "allowed" | "blocked" = "allowed") =>
  [...tree(text, policy).querySelectorAll("style")].map((style) => style.textContent).join("\n");

/** A phone drawn with inline styles, indented and spaced the way models write it. */
const texts = `*Lena's phone buzzes on the nightstand.*

<div style="max-width: 360px; margin: 12px auto; background: #111; border-radius: 36px; padding: 14px;">
    <div style="display: flex; justify-content: space-between; color: #fff; font-size: 12px;">
        <span>2:14 AM</span>
        <span>📶 5G 🔋 23%</span>
    </div>

    <div style="background: #1c1c1e; border-radius: 26px; padding: 12px;">
        <div style="text-align: center; color: #fff; font-weight: 600;">Marcus 🖤</div>

        <div style="display: flex; flex-direction: column; gap: 6px;">
            <div style="align-self: flex-start; background: #3a3a3c; border-radius: 18px 18px 18px 4px; max-width: 75%;">you up?</div>

            <div style="align-self: flex-end; background: #0a84ff; border-radius: 18px 18px 4px 18px; max-width: 75%;">Marcus it's 2am 😩</div>
        </div>
    </div>
</div>

"Unbelievable," she mutters.`;

/** An incoming call screen from a style sheet, as a card's regex script writes it. */
const call = `<style>
.call { width: 390px; height: 640px; background: linear-gradient(#2c3e50, #000); position: relative; }
.call .avatar { animation: ring 1.2s infinite; }
@keyframes ring { 0% { transform: scale(1); } 50% { transform: scale(1.08); } }
@media (max-width: 400px) { .call { border-radius: 0; } }
@import url("https://example.com/theme.css");
@font-face { font-family: Inter; src: url("https://example.com/inter.woff2"); }
</style>
<div class="call">

  <div class="avatar">📞</div>

  <button class="decline">Decline</button> <button class="accept">Accept</button>
</div>`;

describe("a phone drawn in a reply", () => {
  it("stays one block of HTML across blank lines, as showdown keeps it", () => {
    const root = tree(texts);
    expect(root.querySelector("pre")).toBeNull();
    const bubble = [...root.querySelectorAll("div")].find((div) => div.textContent === "you up?");
    expect(bubble?.parentElement?.style.flexDirection).toBe("column");
    expect(root.textContent).toContain("Marcus it's 2am");
  });

  it("keeps the inline styles that draw it", () => {
    const bubble = [...tree(texts).querySelectorAll("div")].find(
      (div) => div.textContent === "you up?",
    );
    expect(bubble?.getAttribute("style")).toContain("var(--look-written, rgb(58, 58, 60))");
    expect(bubble?.style.borderRadius).toBe("18px 18px 18px 4px");
    expect(bubble?.style.maxWidth).toBe("75%");
  });

  it("stops a width in pixels at the width the message has", () => {
    const phone = tree(texts).querySelector("div");
    expect(phone?.style.maxWidth).toBe("min(360px, 100%)");
  });

  it("still renders the Markdown around it", () => {
    const root = tree(texts);
    expect(root.querySelector("p em")?.textContent).toBe("Lena's phone buzzes on the nightstand.");
    expect(root.querySelector("q")?.textContent).toBe('"Unbelievable,"');
  });

  it("does not hold a code fence that shows one", () => {
    const root = tree("```html\n<div>\n\n    <b>x</b>\n</div>\n```");
    expect(root.querySelector("code")?.textContent).toBe("<div>\n\n    <b>x</b>\n</div>\n");
  });

  it("keeps the blank lines of a pre inside it", () => {
    expect(tree("<div>\n<pre>a\n\nb</pre>\n</div>").querySelector("pre")?.textContent).toBe(
      "a\n\nb",
    );
  });

  it("stays HTML while the reply streams and the phone is not closed yet", () => {
    expect(
      tree('<div style="color: red">\n  <span>hi</span>\n\n    <span>there</span>').querySelector(
        "pre",
      ),
    ).toBeNull();
  });
});

describe("a call screen drawn from a style sheet", () => {
  it("keeps its buttons with their classes renamed", () => {
    const buttons = [...tree(call).querySelectorAll("button")].map((button) => button.className);
    expect(buttons).toEqual(["custom-decline", "custom-accept"]);
  });

  it("scopes its rules to messages and points them at the renamed classes", () => {
    const css = sheet(call);
    expect(css).toContain("@scope (.prose-chat) {");
    expect(css).toContain(".custom-call .custom-avatar {");
    expect(css).toContain("width: 390px");
    expect(css).toContain("max-width: 100%");
    expect(css).toContain("@media (max-width: 400px)");
  });

  it("renames its keyframes and the animation that plays them", () => {
    const css = sheet(call);
    expect(css).toContain("@keyframes custom-ring");
    expect(css).toMatch(/animation[^;]*custom-ring/);
  });

  it("drops imports and font faces, which reach past the message", () => {
    const css = sheet(call);
    expect(css).not.toContain("@import");
    expect(css).not.toContain("@font-face");
    expect(css).not.toContain("example.com");
  });

  it("cannot close its own style element", () => {
    const root = tree(String.raw`<style>.a::after { content: "\3c/style>\3cimg src=x>"; }</style>`);
    expect(root.querySelector("img")).toBeNull();
    expect(root.querySelectorAll("style").length).toBe(1);
  });
});

describe("a URL in a style", () => {
  const backdrop =
    '<div style="color: white; background-image: url(https://example.com/bg.png)">x</div>';

  it("loads when external media is allowed", () => {
    expect(tree(backdrop).querySelector("div")?.style.backgroundImage).toContain("example.com");
  });

  it("is held back when external media is blocked, and says so", () => {
    const rendered = render(backdrop, "blocked");
    expect(rendered.html).not.toContain("example.com");
    expect(rendered.html).toContain("var(--look-written, white)");
    expect(rendered.blocked).toBe(true);
  });

  it("is held back in a style sheet too, and protocol-relative ones as well", () => {
    const css = sheet("<style>.a { background: url(//example.com/a.png) red; }</style>", "blocked");
    expect(css).not.toContain("example.com");
    expect(css).toContain("red");
  });

  it("loads from this server whatever the policy", () => {
    expect(
      render('<div style="background-image: url(/backgrounds/a.png)">x</div>', "blocked").blocked,
    ).toBe(false);
  });

  it("goes when it is a script", () => {
    expect(
      render('<div style="background: url(javascript:alert(1))">x</div>', "allowed").html,
    ).not.toContain("javascript");
  });

  it.each([
    [
      "an escaped url() behind a variable",
      String.raw`--a: \75rl(https://example.com/a.png); background-image: var(--a)`,
    ],
    ["a shorthand that holds a variable", "background: url(https://example.com/a.png) var(--e,)"],
    [
      "a string an image-set() takes from a variable",
      "--a: 'https://example.com/a.png'; background-image: image-set(var(--a) 1x)",
    ],
    [
      "a string a src() takes from a variable",
      "--a: 'https://example.com/a.png'; background-image: src(var(--a))",
    ],
    ["an escaped scheme", String.raw`--a: url(https\3a //example.com/a.png)`],
    ["an escaped quote in the URL", String.raw`--a: \75rl("https://example.com/\"a.png")`],
    ["escaped white space before the URL", String.raw`--a: url(\9 https://example.com/a.png)`],
    [
      "a quote in a comment",
      `--a: image-set(/*'*/ 'https://example.com/a.png' 1x); background-image: var(--a)`,
    ],
  ])("cannot hide from the policy behind %s", (_name, css) => {
    const element = document.createElement("div");
    element.setAttribute("style", css);
    for (const text of [`${element.outerHTML}\n`, `<style>.a { ${css} }</style><p>x</p>`]) {
      const { html, blocked } = render(text, "blocked");
      expect(html).not.toMatch(/(?:url|image-set|src)\(/);
      expect(blocked).toBe(true);
      expect(render(text, "allowed").html).toContain("example.com");
      expect(render(text, "allowed").blocked).toBe(false);
    }
  });

  it("leaves variables, local URLs and shorthands alone while media is blocked", () => {
    const { html, blocked } = render(
      '<div style="--tint: red; --pic: url(/a.png); background: var(--pic); color: var(--tint)">x</div>',
      "blocked",
    );
    const style = html.replaceAll("&quot;", '"');
    expect(style).toContain("--tint: red");
    expect(style).toMatch(/--pic: url\("?\/a\.png"?\)/);
    expect(style).toContain("background: var(--pic)");
    expect(blocked).toBe(false);
  });
});

describe("SVG paint and non-anchor href attributes", () => {
  it("blocks external url() in SVG fill and stroke attributes when media is blocked", () => {
    const fillResult = render(
      '<svg viewBox="0 0 10 10"><rect width="10" height="10" fill="url(https://example.com/p.svg#g)"/></svg>',
      "blocked",
    );
    expect(fillResult.blocked).toBe(true);
    expect(fillResult.html).not.toContain("example.com");
    expect(fillResult.html).not.toContain("fill=");

    const strokeResult = render(
      '<svg viewBox="0 0 10 10"><rect width="10" height="10" stroke="url(https://example.com/p.svg#g)"/></svg>',
      "blocked",
    );
    expect(strokeResult.blocked).toBe(true);
    expect(strokeResult.html).not.toContain("example.com");
    expect(strokeResult.html).not.toContain("stroke=");
  });

  it("strips external href on non-anchor SVG elements and marks blocked under blocked policy", () => {
    const blockedResult = render(
      '<svg viewBox="0 0 10 10"><defs><linearGradient href="https://example.com/defs.svg#g"/></defs></svg>',
      "blocked",
    );
    expect(blockedResult.blocked).toBe(true);
    expect(blockedResult.html).not.toContain("example.com");
    expect(blockedResult.html).not.toContain("href=");

    const allowedResult = render(
      '<svg viewBox="0 0 10 10"><defs><linearGradient href="https://example.com/defs.svg#g"/></defs></svg>',
      "allowed",
    );
    expect(allowedResult.blocked).toBe(false);
    expect(allowedResult.html).not.toContain("example.com");
    expect(allowedResult.html).not.toContain("href=");
  });

  it("keeps local fragment refs on SVG elements and external href on anchors when blocked", () => {
    const localResult = render(
      '<svg viewBox="0 0 10 10"><defs><linearGradient id="g"/><linearGradient href="#g"/></defs>' +
        '<rect fill="url(#g)" stroke="url(#g)"/></svg><a href="https://example.com">link</a>',
      "blocked",
      "m-2",
    );
    expect(localResult.blocked).toBe(false);
    expect(localResult.html).toContain('href="#custom-m-2-g"');
    expect(localResult.html).toContain('fill="url(#custom-m-2-g)"');
    expect(localResult.html).toContain('stroke="url(#custom-m-2-g)"');
    expect(localResult.html).toContain('href="https://example.com"');
  });
});
