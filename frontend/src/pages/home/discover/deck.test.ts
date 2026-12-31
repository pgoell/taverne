/** @vitest-environment jsdom */
import { Story } from "@effect/ui/testing";
import { Effect } from "effect";
import { AsyncResult } from "effect/reactivity";
import { describe, expect, it } from "vitest";
import type { Characters_Entry, Chats_RecentChat } from "../../../api/generated.ts";
import { DiscoverPageNoDeps } from "./DiscoverPage.ts";
import {
  buildDeck,
  cardFields,
  cardMotionStyle,
  classifySwipe,
  DiscoverMessage,
  dragPreview,
  initialDiscoverModel,
  LoadDeck,
  mergeQueueTail,
  peekMotionStyle,
  type QueueItem,
  resolvedDeck,
  withoutStem,
  zeroDrag,
} from "./deck.ts";
import { formatUsd } from "./TuningPanel.ts";

const makeCard = (stem: string, overrides: Partial<Characters_Entry> = {}): Characters_Entry => ({
  stem,
  name: stem,
  fav: false,
  modified: 1000,
  size: 100,
  tag_ids: [],
  tags: [],
  ...overrides,
});

describe("discover deck helpers", () => {
  const cards: ReadonlyArray<Characters_Entry> = [
    makeCard("alpha", { fav: true }),
    makeCard("beta"),
    makeCard("gamma", { fav: true }),
    makeCard("delta"),
  ];
  const recent: ReadonlyArray<Chats_RecentChat> = [
    {
      card: "alpha",
      name: "c1",
      last_date: "2026-01-01T00:00:00Z",
      messages: 10,
      last_message: "",
      size: "1 KB",
    },
  ];

  it("shuffles deterministically for a seed and filters unchatted or favourites", () => {
    const first = buildDeck(cards, recent, "all", 42).map((c) => c.stem);
    const second = buildDeck(cards, recent, "all", 42).map((c) => c.stem);
    expect(first).toEqual(second);
    expect(new Set(first)).toEqual(new Set(["alpha", "beta", "gamma", "delta"]));

    const unchatted = buildDeck(cards, recent, "unchatted", 42).map((c) => c.stem);
    expect(unchatted).not.toContain("alpha");
    expect(unchatted).toHaveLength(3);

    const favs = buildDeck(cards, recent, "favourites", 42).map((c) => c.stem);
    expect(new Set(favs)).toEqual(new Set(["alpha", "gamma"]));
  });

  it("omits excluded stems and keeps the relative order of remaining cards", () => {
    const full = buildDeck(cards, recent, "all", 7).map((c) => c.stem);
    const withoutBeta = buildDeck(
      cards.filter((c) => c.stem !== "beta"),
      recent,
      "all",
      7,
    ).map((c) => c.stem);
    expect(withoutBeta).toEqual(full.filter((stem) => stem !== "beta"));

    const remaining = buildDeck(cards, recent, "all", 7, new Set(["beta", "delta"]));
    expect(remaining.map((c) => c.stem)).toEqual(
      full.filter((stem) => stem !== "beta" && stem !== "delta"),
    );
    expect(withoutStem(["alpha", "beta", "gamma"], "beta")).toEqual(["alpha", "gamma"]);
  });

  it("classifies swipe left, right, and up gestures with clear thresholds", () => {
    expect(classifySwipe(-110, 15, true)).toBe("pass");
    expect(classifySwipe(110, -10, true)).toBe("chat");
    expect(classifySwipe(10, -120, true)).toBe("fav");
    expect(classifySwipe(10, -120, false)).toBeNull();
    expect(classifySwipe(40, 5, true)).toBeNull();
    expect(classifySwipe(-95, -95, true)).toBeNull();
  });

  it("computes drag stamp preview and strength", () => {
    expect(dragPreview(-45, 0, true, 90)).toEqual({ outcome: "pass", strength: 0.5 });
    expect(dragPreview(120, 10, true, 90)).toEqual({ outcome: "chat", strength: 1 });
    expect(dragPreview(0, -90, true, 90)).toEqual({ outcome: "fav", strength: 1 });
    expect(dragPreview(5, -5, true, 90)).toEqual({ outcome: null, strength: 0 });
  });

  it("extracts trimmed V2 card fields safely", () => {
    const details = cardFields({
      description: "  A wandering knight. ",
      personality: "Stoic",
      scenario: "",
      first_mes: "*Draws sword*",
      creator_notes: "Built for fantasy RP.",
      creator: "Alice",
      character_version: "1.2",
    });
    expect(details).toEqual({
      description: "A wandering knight.",
      personality: "Stoic",
      scenario: "",
      firstMes: "*Draws sword*",
      creatorNotes: "Built for fantasy RP.",
      creator: "Alice",
      version: "1.2",
    });
    expect(cardFields(undefined).description).toBe("");
  });

  it("pins the visible top and peek cards while merging a refreshed ranked tail", () => {
    const item = (stem: string, reason = ""): QueueItem => ({
      stem,
      score: 1,
      reason,
      ai_tags: [],
      summary: "",
    });
    const current = [item("a", "top"), item("b", "peek"), item("c", "old-tail")];
    const incoming = [item("b", "dup"), item("d", "fresh"), item("e", "fresh2")];
    const merged = mergeQueueTail(current, incoming, new Set(["c"]), 2);
    expect(merged.map((entry) => entry.stem)).toEqual(["a", "b", "d", "e"]);
    expect(merged[0]?.reason).toBe("top");
    expect(merged[1]?.reason).toBe("peek");
  });

  it("formats USD estimates compactly", () => {
    expect(formatUsd(0)).toBe("$0.00");
    expect(formatUsd(0.004)).toBe("<$0.01");
    expect(formatUsd(2.356)).toBe("$2.36");
  });

  it("waits for the server deck before rendering and falls back only on failure", () => {
    const base = initialDiscoverModel();
    const chars = AsyncResult.success(cards);
    const chats = AsyncResult.success(recent);

    expect(resolvedDeck(chars, chats, base).items).toEqual([]);

    const fallback = resolvedDeck(chars, chats, { ...base, deckFailed: true });
    expect(fallback.items).toHaveLength(cards.length);
    expect(fallback.total).toBe(cards.length);

    const queue: ReadonlyArray<QueueItem> = [
      { stem: "delta", score: 1, reason: "", ai_tags: [], summary: "" },
      { stem: "beta", score: 0.9, reason: "", ai_tags: [], summary: "" },
    ];
    const server = resolvedDeck(chars, chats, {
      ...base,
      deckLoaded: true,
      deckTotal: 4,
      queue,
    });
    expect(server.items.map((item) => item.card.stem)).toEqual(["delta", "beta"]);
    expect(server.total).toBe(4);
  });

  it("ignores stale LoadDeck failures from an earlier generation after a filter change", () => {
    Effect.gen(function* () {
      const s = yield* Story.make(DiscoverPageNoDeps, {});
      s.given(
        { ...initialDiscoverModel(), generation: 2, deckLoaded: true },
        {
          characters: cards,
          recent,
          tags: [],
          media: { forbid: false, allowed: [], forbidden: [] },
        },
      );
      s.send(DiscoverMessage.PickedFilter({ filter: "favourites" })).keepPending(LoadDeck);
      expect(s.model.generation).toBe(3);
      expect(s.model.deckLoaded).toBe(false);

      s.send(DiscoverMessage.FailedLoadDeck({ generation: 2, reason: "stale refill" }));
      expect(s.model.deckFailed).toBe(false);
      expect(s.model.error).toBe("");

      s.resolve(
        LoadDeck,
        DiscoverMessage.FailedLoadDeck({ generation: 3, reason: "server down" }),
      ).keepPending("cards");
      expect(s.model.deckFailed).toBe(true);
      expect(s.model.error).toBe("server down");
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("computes resting, dragging, peek, and directional exit card motion styles", () => {
    const resting = cardMotionStyle(zeroDrag, null);
    expect(resting).toEqual({
      transform: "translate3d(0px, 0px, 0) scale(1) rotate(0deg)",
      opacity: "1",
    });
    expect(peekMotionStyle(true)).toEqual(resting);
    expect(peekMotionStyle(false)).toEqual({
      transform: "translate3d(0px, 10px, 0) scale(0.95) rotate(0deg)",
      opacity: "0.6",
    });
    expect(cardMotionStyle(zeroDrag, { stem: "a", outcome: "pass", id: 1 })).toEqual({
      transform: "translate3d(-125%, 24px, 0) scale(1) rotate(-18deg)",
      opacity: "0",
    });
    expect(cardMotionStyle(zeroDrag, { stem: "a", outcome: "chat", id: 2 })).toEqual({
      transform: "translate3d(125%, 24px, 0) scale(1) rotate(18deg)",
      opacity: "0",
    });
    expect(cardMotionStyle(zeroDrag, { stem: "a", outcome: "fav", id: 3 })).toEqual({
      transform: "translate3d(0px, -120%, 0) scale(0.95) rotate(0deg)",
      opacity: "0",
    });
    expect(cardMotionStyle({ dx: 100, dy: 0, allowUp: false, active: true }, null)).toEqual({
      transform: "translate3d(100.0px, 0.0px, 0) scale(1) rotate(4.50deg)",
      opacity: "1",
    });
  });
});
