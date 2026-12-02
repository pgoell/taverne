import { describe, expect, it } from "vitest";
import { fieldsOf, freshSet, setOf, withReply } from "./Set.ts";

const file = {
  version: 2,
  name: "Greetings",
  disableSend: true,
  placeBeforeInput: true,
  injectInput: true,
  color: "rgb(127, 176, 230)",
  onlyBorderColor: true,
  idIndex: 4,
  theirOwnKey: { kept: true },
  qrList: [
    {
      id: 1,
      icon: "fa-hand",
      showLabel: true,
      label: "Wave",
      title: "Say hello",
      message: "*waves*",
      isHidden: true,
      executeOnUser: true,
      automationId: "greet",
      contextList: [{ set: "Moods", isChained: true, alsoTheirs: 7 }],
      somethingNew: "keep me",
    },
    { label: "Bare" },
  ],
};

describe("setOf", () => {
  it("reads every field of a set file", () => {
    const set = setOf(file, "Greetings");
    expect(set.name).toBe("Greetings");
    expect(set.disableSend).toBe(true);
    expect(set.placeBeforeInput).toBe(true);
    expect(set.injectInput).toBe(true);
    expect(set.color).toBe("rgb(127, 176, 230)");
    expect(set.onlyBorderColor).toBe(true);
    expect(set.idIndex).toBe(4);
    expect(set.replies.map((reply) => reply.label)).toEqual(["Wave", "Bare"]);
    expect(set.replies[0]?.contextList).toEqual([
      { set: "Moods", isChained: true, kept: { set: "Moods", isChained: true, alsoTheirs: 7 } },
    ]);
  });

  it("reads a reply that carries only a label as a fresh QuickReply", () => {
    const reply = setOf(file, "Greetings").replies[1];
    expect(reply?.id).toBeNull();
    expect(reply?.icon).toBeNull();
    expect(reply?.message).toBe("");
    expect(reply?.isHidden).toBe(false);
    expect(reply?.executeOnUser).toBe(false);
    expect(reply?.preventAutoExecute).toBe(true);
  });

  it("names the set after the file it was read from when the file names none", () => {
    expect(setOf({ version: 2 }, "Moods").name).toBe("Moods");
  });

  it("reads a set with no qrList as one with no replies", () => {
    expect(setOf({ version: 2, name: "Empty" }, "Empty").replies).toEqual([]);
  });

  it("reads a transparent colour for a set that names none", () => {
    expect(setOf({ version: 2 }, "Moods").color).toBe("transparent");
  });
});

describe("fieldsOf", () => {
  it("always writes version 2, which the save route reads replies under", () => {
    expect(fieldsOf(freshSet("Moods")).version).toBe(2);
  });

  it("puts back the keys the file carried that the editor does not know", () => {
    const fields = fieldsOf(setOf(file, "Greetings"));
    expect(fields.theirOwnKey).toEqual({ kept: true });
    const replies = fields.qrList as ReadonlyArray<Record<string, unknown>>;
    expect(replies[0]?.somethingNew).toBe("keep me");
    const links = replies[0]?.contextList as ReadonlyArray<Record<string, unknown>>;
    expect(links[0]?.alsoTheirs).toBe(7);
  });

  it("round-trips a set file through the typed model", () => {
    const once = fieldsOf(setOf(file, "Greetings"));
    expect(fieldsOf(setOf(once, "Greetings"))).toEqual(once);
  });

  it("leaves out id and icon for a reply that has neither", () => {
    const fields = fieldsOf(setOf({ version: 2, qrList: [{ label: "Bare" }] }, "Moods"));
    const replies = fields.qrList as ReadonlyArray<Record<string, unknown>>;
    expect(replies[0]).not.toHaveProperty("id");
    expect(replies[0]).not.toHaveProperty("icon");
  });

  it("drops an id and an icon the file carried once they are cleared", () => {
    const set = setOf({ version: 2, qrList: [{ id: 3, icon: "fa-hand", label: "Wave" }] }, "Moods");
    const cleared = {
      ...set,
      replies: set.replies.map((reply) => ({ ...reply, id: null, icon: null })),
    };
    const replies = fieldsOf(cleared).qrList as ReadonlyArray<Record<string, unknown>>;
    expect(replies[0]).not.toHaveProperty("id");
    expect(replies[0]).not.toHaveProperty("icon");
  });
});

describe("withReply", () => {
  it("numbers a new reply past idIndex and every id in use", () => {
    const set = withReply(setOf(file, "Greetings"), "Third");
    expect(set.replies.map((reply) => reply.label)).toEqual(["Wave", "Bare", "Third"]);
    expect(set.replies[2]?.id).toBe(6);
    expect(set.idIndex).toBe(6);
  });

  it("numbers the first reply of an empty set", () => {
    const set = withReply(freshSet("Moods"), "First");
    expect(set.replies[0]?.id).toBe(2);
    expect(set.idIndex).toBe(2);
  });
});
