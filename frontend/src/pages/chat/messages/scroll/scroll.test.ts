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
        lastClientHeight: 500,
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
        lastClientHeight: 500,
      }),
    ).toBe(false);
  });

  it("stays pinned when content shrinks or the viewport grows at the bottom", () => {
    expect(
      nextPinnedOnScroll({
        pinned: true,
        scrollTop: 300,
        expectedTop: 500,
        scrollHeight: 800,
        lastHeight: 1000,
        clientHeight: 500,
        lastClientHeight: 500,
      }),
    ).toBe(true);
    expect(
      nextPinnedOnScroll({
        pinned: true,
        scrollTop: 428,
        expectedTop: 500,
        scrollHeight: 1000,
        lastHeight: 1000,
        clientHeight: 572,
        lastClientHeight: 500,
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
        lastClientHeight: 500,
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
        lastClientHeight: 500,
      }),
    ).toBe(false);
  });

  it("does not re-pin when browser scroll anchoring shifts scrollTop with content growth above", () => {
    expect(
      nextPinnedOnScroll({
        pinned: false,
        scrollTop: 685,
        expectedTop: 485,
        scrollHeight: 1200,
        lastHeight: 1000,
        clientHeight: 500,
        lastClientHeight: 500,
      }),
    ).toBe(false);
  });

  it("does not re-pin during an active upward gesture cooldown", () => {
    expect(
      nextPinnedOnScroll({
        pinned: false,
        scrollTop: 492,
        expectedTop: 485,
        scrollHeight: 1000,
        lastHeight: 1000,
        clientHeight: 500,
        lastClientHeight: 500,
        upwardActive: true,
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

const makeScrollBox = (initialHeight: number, initialClientHeight: number) => {
  const node = document.createElement("div");
  let scrollHeight = initialHeight;
  let clientHeight = initialClientHeight;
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
    setClientHeight: (height: number) => {
      clientHeight = height;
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

  it("unpins immediately if the user scrolled upward before the next animation frame fires", () => {
    const rafCallbacks: Array<FrameRequestCallback> = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
      rafCallbacks.push(cb);
      return rafCallbacks.length;
    });
    vi.stubGlobal("cancelAnimationFrame", vi.fn());

    const { node, setScrollHeight } = makeScrollBox(1000, 400);
    const scroller = createAutoScroller(node, { first: 0, streaming: true, replyKey: "r1:2" });
    scroller.start();
    expect(node.scrollTop).toBe(600);

    setScrollHeight(1100);
    scroller.update({ first: 0, streaming: true, replyKey: "r1:2" });
    expect(rafCallbacks.length).toBe(1);

    node.scrollTop = 420;
    rafCallbacks.shift()?.(16);
    expect(node.scrollTop).toBe(420);

    setScrollHeight(1300);
    scroller.update({ first: 0, streaming: true, replyKey: "r1:2" });
    expect(rafCallbacks.length).toBe(0);
    expect(node.scrollTop).toBe(420);

    scroller.dispose();
  });

  it("unpins on slow touch drags, overlay scrollbar grabs, and upward keyboard scrolls", () => {
    const rafCallbacks: Array<FrameRequestCallback> = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
      rafCallbacks.push(cb);
      return rafCallbacks.length;
    });
    vi.stubGlobal("cancelAnimationFrame", vi.fn());

    const { node, setScrollHeight } = makeScrollBox(1000, 400);
    const scroller = createAutoScroller(node, { first: 0, streaming: true, replyKey: "r1:2" });
    scroller.start();

    setScrollHeight(1100);
    scroller.update({ first: 0, streaming: true, replyKey: "r1:2" });

    const touchEvent = (type: string, clientY: number) => {
      const event = new Event(type);
      Object.defineProperty(event, "touches", { value: [{ clientY }] });
      return event;
    };
    node.dispatchEvent(touchEvent("touchstart", 200));
    node.dispatchEvent(touchEvent("touchmove", 201));
    node.dispatchEvent(touchEvent("touchmove", 202));
    node.dispatchEvent(touchEvent("touchmove", 203));
    node.dispatchEvent(new Event("touchend"));
    setScrollHeight(1200);
    scroller.update({ first: 0, streaming: true, replyKey: "r1:2" });
    while (rafCallbacks.length > 0) rafCallbacks.shift()?.(performance.now());
    expect(node.scrollTop).toBe(600);

    scroller.update({ first: 0, streaming: true, replyKey: "r2:3" });
    node.scrollTop = 800;
    node.dispatchEvent(new Event("scroll"));
    Object.defineProperty(node, "clientWidth", { configurable: true, value: 600 });
    vi.spyOn(node, "getBoundingClientRect").mockReturnValue({
      left: 0,
      right: 600,
      width: 600,
      top: 0,
      bottom: 400,
      height: 400,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    });
    const pointerDown = (clientX: number, pointerType: string) => {
      const event = new Event("pointerdown");
      Object.defineProperty(event, "clientX", { value: clientX });
      Object.defineProperty(event, "pointerType", { value: pointerType });
      return event;
    };
    node.dispatchEvent(pointerDown(594, "touch"));
    setScrollHeight(1250);
    scroller.update({ first: 0, streaming: true, replyKey: "r2:3" });
    let now = 16;
    for (let step = 0; step < 80 && rafCallbacks.length > 0; step++) {
      now += 16;
      rafCallbacks.shift()?.(now);
    }
    expect(node.scrollTop).toBe(850);

    node.dispatchEvent(pointerDown(594, "mouse"));
    setScrollHeight(1300);
    scroller.update({ first: 0, streaming: true, replyKey: "r2:3" });
    while (rafCallbacks.length > 0) rafCallbacks.shift()?.(performance.now());
    expect(node.scrollTop).toBe(850);

    scroller.update({ first: 0, streaming: true, replyKey: "r3:4" });
    node.scrollTop = 900;
    node.dispatchEvent(new Event("scroll"));
    node.dispatchEvent(new WheelEvent("wheel", { deltaY: -40, ctrlKey: true }));
    const input = document.createElement("input");
    node.append(input);
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true }));
    setScrollHeight(1350);
    scroller.update({ first: 0, streaming: true, replyKey: "r3:4" });
    for (let step = 0; step < 80 && rafCallbacks.length > 0; step++) {
      now += 16;
      rafCallbacks.shift()?.(now);
    }
    expect(node.scrollTop).toBe(950);

    node.dispatchEvent(new KeyboardEvent("keydown", { key: "PageUp" }));
    setScrollHeight(1400);
    scroller.update({ first: 0, streaming: true, replyKey: "r3:4" });
    while (rafCallbacks.length > 0) rafCallbacks.shift()?.(performance.now());
    expect(node.scrollTop).toBe(950);

    scroller.dispose();
  });

  it("preserves scroll offset when older messages prepend without double-shifting anchored scrolls", () => {
    const { node, setScrollHeight } = makeScrollBox(1000, 400);
    const scroller = createAutoScroller(node, { first: 10, streaming: false, replyKey: null });
    scroller.start();
    expect(node.scrollTop).toBe(600);

    node.scrollTop = 100;
    node.dispatchEvent(new Event("scroll"));

    setScrollHeight(1500);
    scroller.update({ first: 0, streaming: false, replyKey: null });
    expect(node.scrollTop).toBe(600);

    setScrollHeight(1900);
    node.scrollTop = 1000;
    scroller.update({ first: -10, streaming: false, replyKey: null });
    expect(node.scrollTop).toBe(1000);

    scroller.dispose();
  });

  it("stays pinned when a new local reply starts after a layout shift lowered scrollTop", () => {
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

    node.scrollTop = 550;
    setScrollHeight(1300);
    scroller.update({ first: 0, streaming: true, replyKey: "r1:2" });
    expect(rafCallbacks.length).toBe(1);

    let now = 16;
    for (let step = 0; step < 80 && rafCallbacks.length > 0; step++) {
      now += 16;
      rafCallbacks.shift()?.(now);
    }
    expect(node.scrollTop).toBe(900);

    scroller.dispose();
  });
});
