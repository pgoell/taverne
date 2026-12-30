/** @vitest-environment jsdom */
import { beforeEach, describe, expect, it } from "vitest";
import {
  bootstrapFeedbackMode,
  bridgeEndpoint,
  collectCandidates,
  describeElement,
  FEEDBACK_ATTR,
  formatFeedbackPrompt,
  isFeedbackNode,
  isFeedbackToggleShortcut,
  loadFeedbackSettings,
  meaningfulTarget,
  parsePairingHash,
  popoverPosition,
} from "./inspect.ts";

describe("DOM inspection helpers", () => {
  beforeEach(() => {
    window.localStorage.clear();
    window.history.replaceState(null, "", "/");
  });

  it("detects nodes inside the feedback overlay subtree", () => {
    document.body.innerHTML = `
      <div ${FEEDBACK_ATTR}="root"><button id="overlay-btn"><span>Hi</span></button></div>
      <main><button id="page-btn">Send</button></main>
    `;
    const overlaySpan = document.querySelector("#overlay-btn span");
    const pageBtn = document.querySelector("#page-btn");
    expect(isFeedbackNode(overlaySpan)).toBe(true);
    expect(isFeedbackNode(pageBtn)).toBe(false);
    expect(isFeedbackNode(null)).toBe(false);
  });

  it("lifts decorative SVG icon shapes up to their enclosing button", () => {
    document.body.innerHTML = `
      <button id="icon-btn" aria-label="Search">
        <svg aria-hidden="true"><path d="M0 0"></path></svg>
      </button>
    `;
    const path = document.querySelector("path");
    const button = document.querySelector("#icon-btn");
    expect(path).not.toBeNull();
    expect(meaningfulTarget(path as Element)).toBe(button);
  });

  it("describes an element and collects its enclosing candidate chain", () => {
    document.body.innerHTML = `
      <main aria-label="Chat">
        <section class="composer-bar">
          <button id="send-btn" type="submit" aria-label="Send message" data-action="send" class="btn primary">
            Send
          </button>
        </section>
      </main>
    `;
    const button = document.querySelector("#send-btn") as Element;
    const summary = describeElement(button);
    expect(summary.tag).toBe("button");
    expect(summary.label).toBe('<button> "Send message"');
    expect(summary.selector).toBe("button#send-btn");
    expect(summary.text).toBe("Send");
    expect(summary.attributes).toContainEqual({ name: "aria-label", value: "Send message" });
    expect(summary.attributes).toContainEqual({ name: "data-action", value: "send" });
    expect(summary.ancestors.map((a) => a.tag)).toEqual(["section", "main"]);

    const candidates = collectCandidates(button);
    expect(candidates.map((c) => c.tag)).toEqual(["button", "section", "main"]);
  });

  it("consumes a pairing hash fragment, persists bridge config, and strips the hash", () => {
    const encoded = btoa(JSON.stringify({ url: "http://127.0.0.1:4319/", token: "abc-token" }))
      .replaceAll("+", "-")
      .replaceAll("/", "_")
      .replace(/=+$/, "");
    window.history.replaceState(null, "", `/chat/Alice#t3-feedback=${encoded}`);

    expect(bootstrapFeedbackMode(false)).toBe(true);
    expect(window.location.hash).toBe("");
    expect(loadFeedbackSettings(false)).toEqual({
      enabled: true,
      bridgeUrl: "http://127.0.0.1:4319",
      token: "abc-token",
    });
    expect(parsePairingHash("#unrelated")).toBeNull();
    const evilEncoded = btoa(JSON.stringify({ url: "https://evil.example", token: "abc-token" }))
      .replaceAll("+", "-")
      .replaceAll("/", "_")
      .replace(/=+$/, "");
    expect(parsePairingHash(`#t3-feedback=${evilEncoded}`)).toBeNull();
    expect(bridgeEndpoint("http://127.0.0.1:4319/", "abc-token", "/__t3_feedback")).toEqual({
      url: "http://127.0.0.1:4319/__t3_feedback",
      headers: { Accept: "application/json", Authorization: "Bearer abc-token" },
    });
  });
});

describe("popoverPosition and prompt formatting", () => {
  it("places the popover below when room exists, above when near the bottom, and clamps horizontally", () => {
    const viewport = { width: 1000, height: 800 };
    const popover = { width: 360, height: 280 };

    const below = popoverPosition({ x: 400, y: 100, width: 120, height: 40 }, viewport, popover);
    expect(below.top).toBe(150);

    const above = popoverPosition({ x: 400, y: 720, width: 120, height: 40 }, viewport, popover);
    expect(above.top).toBe(430);

    const clampedRight = popoverPosition(
      { x: 950, y: 100, width: 40, height: 40 },
      viewport,
      popover,
    );
    expect(clampedRight.left).toBe(1000 - 360 - 12);
  });

  it("matches Alt+Shift+F on both standard layouts and macOS Option-composed keys", () => {
    expect(
      isFeedbackToggleShortcut({
        key: "Ï",
        code: "KeyF",
        alt: true,
        shift: true,
        ctrl: false,
        meta: false,
      }),
    ).toBe(true);
    expect(
      isFeedbackToggleShortcut({
        key: "F",
        code: "KeyF",
        alt: true,
        shift: true,
        ctrl: false,
        meta: false,
      }),
    ).toBe(true);
    expect(
      isFeedbackToggleShortcut({
        key: "f",
        code: "KeyG",
        alt: true,
        shift: true,
        ctrl: false,
        meta: false,
      }),
    ).toBe(false);
    expect(
      isFeedbackToggleShortcut({
        key: "Ï",
        code: "KeyF",
        alt: true,
        shift: true,
        ctrl: false,
        meta: false,
        defaultPrevented: true,
      }),
    ).toBe(false);
  });

  it("formats live deployment prompts with origin context", () => {
    document.body.innerHTML = `<nav aria-label="Main"><a href="/worlds">Lorebooks</a></nav>`;
    const link = document.querySelector("a") as Element;
    const summary = { ...describeElement(link), origin: "https://taverne.pgoell.com" };
    const prompt = formatFeedbackPrompt("Rename this link to Worlds", summary);
    expect(prompt).toContain("[Frontend UI Feedback]");
    expect(prompt).toContain("Origin: https://taverne.pgoell.com");
    expect(prompt).toContain("Rename this link to Worlds");
    expect(prompt).toContain('href="/worlds"');
    expect(prompt).toContain("after commit and deploy");
  });
});
