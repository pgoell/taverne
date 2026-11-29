/** @vitest-environment jsdom */
import { describe, expect, it } from "vitest";
import { render } from "./Prose.ts";

/** jsdom serves the page from here, so this origin is the page's own. */
const here = "http://localhost:3000";

const allowed = (text: string) => render(text, "allowed");
const blocked = (text: string) => render(text, "blocked");

describe("render", () => {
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
