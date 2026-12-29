/** @vitest-environment jsdom */
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  BOTTOM_THRESHOLD,
  computeSmoothStep,
  createAutoScroller,
  nextPinnedOnScroll,
} from "./scroll.ts";

describe("nextPinnedOnScroll", () => {
  it("keeps pinned state on programmatic scroll within tolerance", () => {
    expect(
      nextPinnedOnScroll({
        pinned: true,
        scrollTop: 500.5,
        expectedTop: 500,
        scrollHeight: 1000,
        lastHeight: 1000,
        clientHeight: 500,
      }),
    ).toBe(true);
  });

  it("unpins immediately when scrolling upward even slightly near the bottom", () => {
    expect(
      nextPinnedOnScroll({
        pinned: true,
        scrollTop: 485,
        expectedTop: 500,
        scrollHeight: 1000,
        lastHeight: 1000,
        clientHeight: 500,
      }),
    ).toBe(false);
  });

  it("stays pinned when content shrinks at the bottom such as a folding tracker", () => {
    expect(
      nextPinnedOnScroll({
        pinned: true,
        scrollTop: 300,
        expectedTop: 500,
        scrollHeight: 800,
        lastHeight: 1000,
        clientHeight: 500,
      }),
    ).toBe(true);
  });

  it("re-pins only when scrolling down within BOTTOM_THRESHOLD of the end", () => {
    expect(
      nextPinnedOnScroll({
        pinned: false,
        scrollTop: 500 - BOTTOM_THRESHOLD,
        expectedTop: 400,
        scrollHeight: 1000,
        lastHeight: 1000,
        clientHeight: 500,
      }),
    ).toBe(true);
    expect(
      nextPinnedOnScroll({
        pinned: false,
        scrollTop: 500 - BOTTOM_THRESHOLD - 10,
        expectedTop: 400,
        scrollHeight: 1000,
        lastHeight: 1000,
        clientHeight: 500,
      }),
    ).toBe(false);
  });
});

describe("computeSmoothStep", () => {
  it("advances smoothly toward target and converges cleanly without overshooting", () => {
    let pos = 0;
    const target = 200;
    for (let frame = 0; frame < 60 && pos < target; frame++) {
      const next = computeSmoothStep(pos, target, 16);
      expect(next).toBeGreaterThan(pos);
      expect(next).toBeLessThanOrEqual(target);
      pos = next;
    }
    expect(pos).toBe(target);
  });

  it("snaps directly when already within 1.5px of target", () => {
    expect(computeSmoothStep(199, 200, 16)).toBe(200);
  });
});

const makeScrollBox = (initialHeight: number, clientHeight: number) => {
  const node = document.createElement("div");
  let scrollHeight = initialHeight;
  let scrollTop = 0;
  Object.defineProperty(node, "scrollHeight", {
    configurable: true,
    get: () => scrollHeight,
  });
  Object.defineProperty(node, "clientHeight", {
    configurable: true,
    get: () => clientHeight,
  });
  Object.defineProperty(node, "scrollTop", {
    configurable: true,
    get: () => scrollTop,
    set: (value: number) => {
      const max = Math.max(0, scrollHeight - clientHeight);
      scrollTop = Math.max(0, Math.min(max, value));
    },
  });
  return {
    node,
    setScrollHeight: (height: number) => {
      scrollHeight = height;
    },
  };
};

describe("ScrollToEnd mount", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("unpins on upward wheel, ignores group/remote streaming edges, and re-pins only on a new local reply", () => {
    const rafCallbacks: Array<FrameRequestCallback> = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
      rafCallbacks.push(cb);
      return rafCallbacks.length;
    });
    vi.stubGlobal("cancelAnimationFrame", vi.fn());

    const { node, setScrollHeight } = makeScrollBox(1000, 400);
    const scroller = createAutoScroller(node, { first: 0, streaming: false, replyKey: null });
    scroller.start();
    expect(node.scrollTop).toBe(600);

    scroller.update({ first: 0, streaming: true, replyKey: "r1:2" });
    setScrollHeight(1100);
    scroller.update({ first: 0, streaming: true, replyKey: "r1:2" });

    node.dispatchEvent(new WheelEvent("wheel", { deltaY: -40 }));
    node.scrollTop = 580;
    node.dispatchEvent(new Event("scroll"));

    setScrollHeight(1300);
    scroller.update({ first: 0, streaming: false, replyKey: "r1:2" });
    scroller.update({ first: 0, streaming: true, replyKey: "r1:2" });
    while (rafCallbacks.length > 0) rafCallbacks.shift()?.(performance.now());
    expect(node.scrollTop).toBe(580);

    scroller.update({ first: 0, streaming: false, replyKey: null });
    setScrollHeight(1350);
    scroller.update({ first: 0, streaming: true, replyKey: null });
    while (rafCallbacks.length > 0) rafCallbacks.shift()?.(performance.now());
    expect(node.scrollTop).toBe(580);

    scroller.update({ first: 0, streaming: false, replyKey: null });
    setScrollHeight(1400);
    scroller.update({ first: 0, streaming: true, replyKey: "r2:4" });
    let now = 16;
    for (let step = 0; step < 80 && rafCallbacks.length > 0; step++) {
      now += 16;
      rafCallbacks.shift()?.(now);
    }
    expect(node.scrollTop).toBe(1000);

    scroller.dispose();
  });

  it("preserves scroll offset when older messages prepend while unpinned", () => {
    const { node, setScrollHeight } = makeScrollBox(1000, 400);
    const scroller = createAutoScroller(node, { first: 10, streaming: false, replyKey: null });
    scroller.start();
    expect(node.scrollTop).toBe(600);

    node.scrollTop = 100;
    node.dispatchEvent(new Event("scroll"));

    setScrollHeight(1500);
    scroller.update({ first: 0, streaming: false, replyKey: null });
    expect(node.scrollTop).toBe(600);

    scroller.dispose();
  });
});
