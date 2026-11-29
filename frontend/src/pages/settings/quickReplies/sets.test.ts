import { describe, expect, it } from "vitest";
import {
  freshReply,
  freshSet,
  type QuickReplySet,
} from "../../../queries/extensions/quickReplies/Set.ts";
import {
  isTaken,
  movedReply,
  movedSet,
  runsItself,
  shownSet,
  unpickedOf,
  withContextChained,
  withContextLink,
  withoutContextLink,
  withoutReply,
  withoutSet,
  withReplyFlag,
  withReplyText,
  withSet,
} from "./sets.ts";

const list = [
  { set: "Greetings", is_visible: true },
  { set: "Moods", is_visible: false },
];

const set: QuickReplySet = {
  ...freshSet("Greetings"),
  replies: [
    { ...freshReply, label: "Wave", icon: "fa-hand" },
    { ...freshReply, label: "Smile" },
  ],
};

describe("withSet", () => {
  it("adds a set at the end with its buttons shown", () => {
    expect(withSet(list, "Combat")).toEqual([...list, { set: "Combat", is_visible: true }]);
  });

  it("leaves the list alone for a set it already holds", () => {
    expect(withSet(list, "Moods")).toBe(list);
  });
});

describe("withoutSet", () => {
  it("drops the set at that place", () => {
    expect(withoutSet(list, 0)).toEqual([{ set: "Moods", is_visible: false }]);
  });
});

describe("movedSet", () => {
  it("swaps a set with its neighbour", () => {
    expect(movedSet(list, 0, 1).map((shown) => shown.set)).toEqual(["Moods", "Greetings"]);
  });

  it("leaves the list alone at either end", () => {
    expect(movedSet(list, 0, -1)).toBe(list);
    expect(movedSet(list, 1, 1)).toBe(list);
  });
});

describe("shownSet", () => {
  it("turns one set's buttons on without touching the others", () => {
    expect(shownSet(list, 1, true)).toEqual([
      { set: "Greetings", is_visible: true },
      { set: "Moods", is_visible: true },
    ]);
  });
});

describe("unpickedOf", () => {
  it("offers only the sets the list does not hold", () => {
    expect(unpickedOf(list, ["Greetings", "Moods", "Combat"])).toEqual(["Combat"]);
  });
});

describe("withoutReply", () => {
  it("drops the reply at that place", () => {
    expect(withoutReply(set, 0).replies.map((reply) => reply.label)).toEqual(["Smile"]);
  });
});

describe("movedReply", () => {
  it("swaps a reply with its neighbour", () => {
    expect(movedReply(set, 1, -1).replies.map((reply) => reply.label)).toEqual(["Smile", "Wave"]);
  });
});

describe("withReplyText", () => {
  it("writes one text field of one reply", () => {
    const next = withReplyText(set, 1, "message", "/echo hi");
    expect(next.replies[1]?.message).toBe("/echo hi");
    expect(next.replies[0]?.message).toBe("");
  });

  it("clears the icon when its text is emptied, so the file carries none", () => {
    expect(withReplyText(set, 0, "icon", "").replies[0]?.icon).toBeNull();
    expect(withReplyText(set, 0, "icon", "fa-star").replies[0]?.icon).toBe("fa-star");
  });
});

describe("withReplyFlag", () => {
  it("turns one switch of one reply", () => {
    const next = withReplyFlag(set, 0, "executeOnAi", true);
    expect(next.replies[0]?.executeOnAi).toBe(true);
    expect(next.replies[1]?.executeOnAi).toBe(false);
  });
});

describe("context links", () => {
  it("links a set into a reply's context menu once", () => {
    const once = withContextLink(set, 0, "Moods");
    expect(once.replies[0]?.contextList).toEqual([{ set: "Moods", isChained: false, kept: {} }]);
    expect(withContextLink(once, 0, "Moods").replies[0]?.contextList).toHaveLength(1);
  });

  it("chains and unlinks one entry", () => {
    const linked = withContextLink(set, 0, "Moods");
    expect(withContextChained(linked, 0, 0, true).replies[0]?.contextList[0]?.isChained).toBe(true);
    expect(withoutContextLink(linked, 0, 0).replies[0]?.contextList).toEqual([]);
  });
});

describe("runsItself", () => {
  it("is true for a reply that any trigger fires", () => {
    expect(runsItself(freshReply)).toBe(false);
    expect(runsItself({ ...freshReply, executeOnNewChat: true })).toBe(true);
    expect(runsItself({ ...freshReply, automationId: "greet" })).toBe(true);
  });
});

describe("isTaken", () => {
  it("finds a set of that name, whatever its case", () => {
    expect(isTaken(["Greetings", "Tone"], "greetings")).toBe(true);
  });

  it("lets a new name through", () => {
    expect(isTaken(["Greetings", "Tone"], "Scene")).toBe(false);
  });
});
