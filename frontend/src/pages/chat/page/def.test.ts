import { describe, expect, it } from "vitest";
import type { Picture } from "../extensions/caption/PictureRow.ts";
import { type ChatPage, type Message, parentChatOf, usageBadge } from "../messages/Message.ts";
import { prependEarlier, shownMessages } from "../messages/Pending.ts";
import { restored, sending } from "./def.ts";

const door: Picture = { url: "/user/images/Bea/1.png", kind: "image", captioning: false };

describe("sending", () => {
  it("empties the composer and keeps what it held", () => {
    expect(sending({ draft: "hello", picture: door })).toEqual({
      draft: "",
      notice: "",
      picture: null,
      sent: { draft: "hello", picture: door },
    });
  });
});

describe("restored", () => {
  it("gives the text and the picture back when the send reached nothing", () => {
    expect(restored({ draft: "", picture: null, sent: { draft: "hello", picture: door } })).toEqual(
      { draft: "hello", picture: door, sent: null },
    );
  });

  it("leaves the composer alone once the chat holds the message", () => {
    expect(restored({ draft: "", picture: null, sent: null })).toEqual({
      draft: "",
      picture: null,
      sent: null,
    });
  });

  it("keeps what the person wrote or attached while the send was out", () => {
    expect(
      restored({ draft: "wait", picture: door, sent: { draft: "hello", picture: null } }),
    ).toEqual({ draft: "wait", picture: door, sent: null });
  });
});

const msg = (mes: string): Message => ({ name: "Mira", mes });

describe("prependEarlier and shownMessages", () => {
  it("prepends older pages without duplicating overlapping indices and drops stale revisions", () => {
    const first = prependEarlier(null, {
      revision: "r1",
      start: 2,
      messages: [msg("m2"), msg("m3")],
    });
    const merged = prependEarlier(first, {
      revision: "r1",
      start: 0,
      messages: [msg("m0"), msg("m1"), msg("m2")],
    });
    expect(merged.start).toBe(0);
    expect(merged.messages.map((m) => m.mes)).toEqual(["m0", "m1", "m2", "m3"]);

    const page: ChatPage = {
      revision: "r1",
      total: 5,
      start: 3,
      messages: [msg("m3"), msg("m4")],
      note: { prompt: "", interval: 0, position: 1, depth: 4, role: 0 },
    };
    const shown = shownMessages(page, null, null, merged);
    expect(shown.map((row) => [row.index, row.message.mes])).toEqual([
      [0, "m0"],
      [1, "m1"],
      [2, "m2"],
      [3, "m3"],
      [4, "m4"],
    ]);

    const shifted = shownMessages({ ...page, revision: "r2", start: 4 }, null, null, merged);
    expect(shifted.map((row) => [row.index, row.message.mes])).toEqual([
      [4, "m3"],
      [5, "m4"],
    ]);
  });
});

describe("usageBadge", () => {
  it("reports cached percentage when prompt cache hits", () => {
    const badge = usageBadge({
      name: "Mira",
      mes: "hi",
      extra: {
        token_count: 80,
        model: "anthropic/claude-sonnet-4",
        usage: { prompt: 1000, cached: 900, completion: 80 },
      },
    });
    expect(badge?.label).toBe("80t · 90% cached");
    expect(badge?.cached).toBe(true);
    expect(badge?.title).toContain("anthropic/claude-sonnet-4");
  });

  it("falls back to token_count when usage is absent", () => {
    const badge = usageBadge({ name: "Mira", mes: "hi", extra: { token_count: 42 } });
    expect(badge).toEqual({ label: "42t", title: "42 completion tokens", cached: false });
  });
});

describe("rewind and parentChatOf", () => {
  it("hides every message from index onward during rewind undo window", () => {
    const page: ChatPage = {
      revision: "r1",
      total: 4,
      start: 0,
      messages: [msg("m0"), msg("m1"), msg("m2"), msg("m3")],
      note: { prompt: "", interval: 0, position: 1, depth: 4, role: 0 },
    };
    const shown = shownMessages(page, null, { index: 2, from: true }, null);
    expect(shown.map((row) => row.index)).toEqual([0, 1]);
  });

  it("reads main_chat from header metadata", () => {
    expect(parentChatOf({ chat_metadata: { main_chat: "Morning" } })).toBe("Morning");
    expect(parentChatOf({ chat_metadata: {} })).toBeUndefined();
    expect(parentChatOf(null)).toBeUndefined();
  });
});
