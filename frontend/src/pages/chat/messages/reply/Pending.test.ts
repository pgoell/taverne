import { Effect, Layer, Stream } from "effect";
import { HttpClient, HttpClientError, HttpClientResponse } from "effect/http";
import { describe, expect, it } from "vitest";
import { Taverne } from "../../../../api/Taverne.ts";
import type { ChatPage, Message } from "../Message.ts";
import { prependEarlier, replying, shownMessages, started, toolsCalled } from "./Pending.ts";
import { openReplyStream } from "./Stream.ts";

const pageOf = (messages: ReadonlyArray<Message>, revision = "r1", start = 0): ChatPage => ({
  revision,
  total: start + messages.length,
  start,
  messages,
  note: { prompt: "", interval: 0, position: 1, depth: 4, role: 0 },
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

  it("keeps showing the paced streaming message even after the server saves the final revision", () => {
    const savedPage: ChatPage = {
      revision: "r3",
      total: 4,
      start: 0,
      messages: [
        msg("m0"),
        msg("m1"),
        { name: "You", is_user: true, mes: "hi" },
        msg("Full reply text"),
      ],
      note: { prompt: "", interval: 0, position: 1, depth: 4, role: 0 },
    };
    const activeReply = {
      user: { name: "You", is_user: true, mes: "hi" },
      earlier: [],
      streamed: { name: "Mira", is_user: false, mes: "Full " },
      done: false,
      base: 2,
      from: "r1",
      last: null,
      revision: null,
      auto: false,
    };
    const shown = shownMessages(savedPage, activeReply, null, null);
    expect(shown.map((row) => [row.index, row.message.mes, row.streaming, row.stored])).toEqual([
      [0, "m0", false, true],
      [1, "m1", false, true],
      [2, "hi", false, true],
      [3, "Full ", true, false],
    ]);

    const finished = shownMessages(
      savedPage,
      { ...activeReply, done: true, revision: "r3" },
      null,
      null,
    );
    expect(finished.map((row) => [row.index, row.message.mes, row.streaming, row.stored])).toEqual([
      [0, "m0", false, true],
      [1, "m1", false, true],
      [2, "hi", false, true],
      [3, "Full reply text", false, true],
    ]);
  });

  it("hides every message from index onward during rewind undo window", () => {
    const page = pageOf([msg("m0"), msg("m1"), msg("m2"), msg("m3")]);
    const shown = shownMessages(page, null, { index: 2, from: true }, null);
    expect(shown.map((row) => row.index)).toEqual([0, 1]);
  });
});

describe("started parity for group last_round and media-only sends", () => {
  it("regenerates only the final message when it has no gen_id", () => {
    const page = pageOf([
      { name: "You", is_user: true, mes: "hi" },
      { name: "Ada", is_user: false, mes: "older" },
      { name: "Bea", is_user: false, mes: "latest" },
    ]);
    const reply = started({
      kind: "regenerate",
      text: "",
      page,
      speaker: null,
      user: "You",
      auto: false,
    });
    expect(reply?.base).toBe(2);
  });

  it("stops regenerating a group round when an earlier message lacks a matching gen_id", () => {
    const page = pageOf([
      { name: "You", is_user: true, mes: "hi" },
      { name: "Ada", is_user: false, mes: "no id" },
      { name: "Bea", is_user: false, mes: "round 2a", extra: { gen_id: "g2" } },
      { name: "Cleo", is_user: false, mes: "round 2b", extra: { gen_id: "g2" } },
    ]);
    const reply = started({
      kind: "regenerate",
      text: "",
      page,
      speaker: null,
      user: "You",
      auto: false,
    });
    expect(reply?.base).toBe(2);
  });

  it("builds an optimistic user message for media-only sends even when text is empty", () => {
    const page = pageOf([{ name: "Ada", is_user: false, mes: "hello" }]);
    const media = [{ url: "/user/images/Ada/1.png", type: "image" as const }];
    const reply = started({
      kind: "send",
      text: "",
      page,
      speaker: "Ada",
      user: "You",
      auto: false,
      media,
    });
    expect(reply?.user).not.toBeNull();
    expect(reply?.user?.mes).toBe("");
    expect(reply?.user?.extra?.media).toEqual(media);
    const shown = shownMessages(page, reply ?? null, null, null);
    expect(shown.map((row) => [row.index, row.message.is_user === true])).toEqual([
      [0, false],
      [1, true],
      [2, false],
    ]);
  });
});

describe("toolsCalled across multi-round tool replies", () => {
  it("moves round-0 text into earlier, advances base past the tool message, and resets streamed", () => {
    const initialPage = pageOf([{ name: "Ada", is_user: false, mes: "Greeting" }], "r0");
    const first = started({
      kind: "send",
      text: "Roll a die",
      page: initialPage,
      speaker: "Ada",
      user: "You",
      auto: false,
    });
    if (first === undefined) throw new Error("expected reply");

    const round0 = { ...first, streamed: { ...first.streamed, mes: "Let me roll." } };
    const afterTools = toolsCalled(round0, 3, "r2");
    expect(afterTools.earlier.map((m) => m.mes)).toEqual(["Let me roll."]);
    expect(afterTools.base).toBe(4);
    expect(afterTools.streamed.mes).toBe("");

    const round1 = { ...afterTools, streamed: { ...afterTools.streamed, mes: "You rolled 6." } };

    const beforeRefresh = shownMessages(initialPage, round1, null, null);
    expect(
      beforeRefresh.map((row) => [row.index, row.message.mes, row.streaming, row.stored]),
    ).toEqual([
      [0, "Greeting", false, true],
      [1, "Roll a die", false, false],
      [2, "Let me roll.", false, false],
      [4, "You rolled 6.", true, false],
    ]);

    const afterRefreshPage = pageOf(
      [
        { name: "Ada", is_user: false, mes: "Greeting" },
        { name: "You", is_user: true, mes: "Roll a die" },
        { name: "Ada", is_user: false, mes: "Let me roll." },
        { name: "System", is_system: true, mes: "tool calls" },
      ],
      "r2",
    );
    const afterRefresh = shownMessages(afterRefreshPage, round1, null, null);
    expect(
      afterRefresh.map((row) => [row.index, row.message.mes, row.streaming, row.stored]),
    ).toEqual([
      [0, "Greeting", false, true],
      [1, "Roll a die", false, true],
      [2, "Let me roll.", false, true],
      [3, "tool calls", false, true],
      [4, "You rolled 6.", true, false],
    ]);

    const finishedPage = pageOf(
      [...afterRefreshPage.messages, { name: "Ada", is_user: false, mes: "You rolled 6." }],
      "r3",
    );
    expect(replying({ ...round1, done: true, revision: "r3" }, finishedPage)).toBe(false);
  });
});

describe("StreamReply SSE handling", () => {
  const runStream = (
    respond: (
      request: Parameters<Parameters<typeof HttpClient.make>[0]>[0],
    ) => Effect.Effect<HttpClientResponse.HttpClientResponse, HttpClientError.HttpClientError>,
  ) => {
    const server = Layer.succeed(HttpClient.HttpClient, HttpClient.make(respond));
    const layer = Taverne.layer("http://taverne.test").pipe(Layer.provide(server));
    return Effect.gen(function* () {
      const taverne = yield* Taverne;
      const stream = openReplyStream(taverne, {
        owner: { card: "Ada" },
        chat: "Morning",
        revision: "r1",
        kind: "send",
        text: "Roll",
        member: null,
        auto: false,
        media: [],
      });
      return [...(yield* Stream.runCollect(stream))];
    }).pipe(Effect.provide(layer), Effect.runPromise);
  };

  it("emits CalledTools for type: tools SSE events in order between rounds", async () => {
    const sse = [
      'event: saved\ndata: {"type":"saved","index":1,"revision":"r2"}\n\n',
      'event: text\ndata: {"type":"text","text":"Let me check."}\n\n',
      'event: tools\ndata: {"type":"tools","index":3,"revision":"r3","message":{"name":"System","mes":"tools"},"failed":[]}\n\n',
      'event: text\ndata: {"type":"text","text":"Done!"}\n\n',
      'event: done\ndata: {"type":"done","finish":"stop","revision":"r4","left_out":[]}\n\n',
    ].join("");
    const messages = await runStream((request) =>
      Effect.succeed(
        HttpClientResponse.fromWeb(
          request,
          new Response(sse, { status: 200, headers: { "content-type": "text/event-stream" } }),
        ),
      ),
    );
    const toolsIndex = messages.findIndex((m) => m._tag === "CalledTools");
    expect(toolsIndex).toBeGreaterThan(0);
    expect(messages[toolsIndex]).toMatchObject({
      _tag: "CalledTools",
      revision: "r3",
      index: 3,
    });
    const beforeTools = messages
      .slice(0, toolsIndex)
      .filter((m) => m._tag === "ReceivedText")
      .map((m) => m.text)
      .join("");
    const afterTools = messages
      .slice(toolsIndex + 1)
      .filter((m) => m._tag === "ReceivedText")
      .map((m) => m.text)
      .join("");
    expect(beforeTools).toBe("Let me check.");
    expect(afterTools).toBe("Done!");
  });

  it("routes non-stream DecodeError to FailedReply rather than LostReply", async () => {
    const messages = await runStream((request) =>
      Effect.fail(
        new HttpClientError.HttpClientError({
          reason: new HttpClientError.DecodeError({
            request,
            response: HttpClientResponse.fromWeb(
              request,
              new Response("{bad", {
                status: 200,
                headers: { "content-type": "application/json" },
              }),
            ),
            cause: new SyntaxError("Unexpected token"),
          }),
        }),
      ),
    );
    expect(messages.some((m) => m._tag === "FailedReply")).toBe(true);
    expect(messages.some((m) => m._tag === "LostReply")).toBe(false);
  });
});
