/** @vitest-environment jsdom */
import { type Mount, Router, type View } from "@effect/ui";
import { HtmlScene } from "@effect/ui/html/testing";
import { Locator, TestQuery } from "@effect/ui/testing";
import { Effect, Layer } from "effect";
import { HttpClient, HttpClientResponse } from "effect/http";
import { describe, expect, it } from "vitest";
import { Taverne } from "../../../api/Taverne.ts";
import { type Character, ReadCharacter } from "../../../queries/characters/ReadCharacter.ts";
import { AppRoute } from "../../../routes.ts";
import { ChatPageMessage, PickSwipe, SwitchMessageLook } from "../actions.ts";
import { ChatPageNoDeps } from "../ChatPage.ts";
import type { Picture } from "../extensions/caption/PictureRow.ts";
import {
  type ChatPage,
  formatCost,
  type Message,
  parentChatOf,
  usageBadge,
} from "../messages/Message.ts";
import { prependEarlier, shownMessages } from "../messages/reply/Pending.ts";
import { StreamReply } from "../messages/reply/Stream.ts";
import { closeOverlayKey, restored, sending } from "./def.ts";
import { ChatsPanelEvents } from "./panels/history/actions.ts";
import { ChatsPanel } from "./panels/history/ChatsPanel.ts";
import { NotePanelNoDeps } from "./panels/note/NotePanel.ts";
import { SummaryPanelNoDeps } from "./panels/SummaryPanel.ts";

const door: Picture = { url: "/user/images/Bea/1.png", kind: "image", captioning: false };

describe("sending", () => {
  it("empties the composer and keeps what it held", () => {
    expect(sending({ draft: "hello", picture: door })).toEqual({
      draft: "",
      notice: "",
      tray: false,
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
    expect(badge?.label).toBe("80t - 90% cached");
    expect(badge?.cacheLabel).toBe("90% cached");
    expect(badge?.cached).toBe(true);
    expect(badge?.title).toContain("anthropic/claude-sonnet-4");
  });

  it("falls back to token_count when usage is absent", () => {
    const badge = usageBadge({ name: "Mira", mes: "hi", extra: { token_count: 42 } });
    expect(badge).toEqual({ label: "42t", title: "42 completion tokens", cached: false });
  });

  it("formats message costs cleanly across ranges", () => {
    expect(formatCost(0)).toBe("$0.00");
    expect(formatCost(0.00003)).toBe("<$0.0001");
    expect(formatCost(0.0004)).toBe("$0.0004");
    expect(formatCost(0.0042)).toBe("$0.0042");
    expect(formatCost(0.0348)).toBe("$0.035");
    expect(formatCost(0.142)).toBe("$0.14");
    expect(formatCost(1.256)).toBe("$1.26");

    const priced: Message = {
      name: "Mira",
      mes: "hi",
      extra: {
        token_count: 80,
        model: "anthropic/claude-sonnet-4",
        usage: { prompt: 1000, cached: 900, completion: 80, cost: 0.0042 },
      },
    };
    const hidden = usageBadge(priced, false);
    expect(hidden?.costLabel).toBeUndefined();
    expect(hidden?.title).not.toContain("$0.0042");

    const shown = usageBadge(priced, true);
    expect(shown?.costLabel).toBe("$0.0042");
    expect(shown?.title).toContain("$0.0042");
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

const collectMounts = (node: View.Node<unknown, unknown>, found: Array<Mount.Any> = []) => {
  if (node._tag === "Element") {
    if (node.mount !== undefined) found.push(node.mount);
    for (const child of node.children) collectMounts(child, found);
  }
  return found;
};

const opened = (
  named: Pick<Character, "name" | "chatName">,
  message: Message,
  options?: { readonly showCost?: boolean; readonly totalCost?: number },
) =>
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(ChatPageNoDeps, {
      owner: { card: named.name },
      chat: "Morning",
    });
    s.loaded("chats", [
      {
        name: "Morning",
        messages: 1,
        last_date: "2026-12-29T15:00:00Z",
        last_message: message.mes,
        size: "1 KB",
      },
    ])
      .loaded("page", {
        revision: "rev-1",
        total: 1,
        start: 0,
        messages: [message],
        note: { prompt: "", interval: 0, position: 1, depth: 4, role: 0 },
        ...(options?.totalCost === undefined ? {} : { total_cost: options.totalCost }),
      })
      .loaded("character", {
        ...named,
        description: "",
        creator_notes: "",
        tags: [],
        fav: false,
        world: "",
      })
      .loaded("personas", { personas: [], active: null })
      .loaded("media", { forbid: false, allowed: [], forbidden: [] })
      .loaded("look", {
        look: "theme",
        show_thinking: true,
        show_internal_states: true,
        show_cost: options?.showCost ?? false,
      })
      .loaded("display", { scripts: [], unallowed: [] })
      .loaded("captioning", { auto_mode: false, source: "multimodal", prompt: "", template: "" })
      .loaded("commands", [])
      .loaded("remote", null);
    for (const mount of collectMounts(s.view)) s.expectMount(mount);
    return s;
  });

describe("ChatPage keyboard subscriptions", () => {
  it("handles both search and swipe shortcuts through one document keydown subscription", () => {
    Effect.gen(function* () {
      const s = yield* opened(
        { name: "Alice", chatName: "Alice" },
        {
          name: "Alice",
          is_user: false,
          mes: "Second greeting",
          swipes: ["First greeting", "Second greeting"],
          swipe_id: 1,
        },
      );

      expect(s.subscriptions).toEqual(['@effect/ui/html/document:"keydown"']);

      s.fireDocument("keydown", { key: "f", ctrl: true }).expectDefaultPrevented();
      expect(s.get(Locator.attr("aria-label", "Search in chat")).attrs?.["aria-pressed"]).toBe(
        "true",
      );

      s.fireDocument("keydown", { key: "ArrowLeft", editable: true }).expectIgnored();

      s.fireDocument("keydown", { key: "ArrowLeft" })
        .expectDefaultPrevented()
        .expectHas(PickSwipe)
        .resolve(PickSwipe, ChatPageMessage.ChangedChat());

      s.click(Locator.attr("aria-label", "Chats"));
      expect(s.get(Locator.attr("aria-label", "Chats")).attrs?.["aria-expanded"]).toBe("true");

      const push = Router.push(
        AppRoute,
        AppRoute.Chat({ params: { card: "Alice" }, search: { chat: "Morning", at: 0 } }),
      );
      s.childEmit(ChatsPanel, "history", ChatsPanelEvents.Picked({ chat: "Morning", at: 0 }))
        .expectHas(push)
        .resolve(push, "navigated");
      expect(s.get(Locator.attr("aria-label", "Chats")).attrs?.["aria-expanded"]).toBe("false");
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("closes read-only overlays on Escape only outside editable fields and keeps unsaved note drafts", () => {
    expect(closeOverlayKey({ menu: true, inspecting: false, about: false })).toEqual(
      ChatPageMessage.ClosedMenu(),
    );
    expect(closeOverlayKey({ menu: false, inspecting: true, about: false })).toEqual(
      ChatPageMessage.ClickedInspect(),
    );
    expect(closeOverlayKey({ menu: false, inspecting: false, about: true })).toEqual(
      ChatPageMessage.ClickedAbout(),
    );
    expect(closeOverlayKey({ menu: false, inspecting: false, about: false })).toBeUndefined();

    Effect.gen(function* () {
      const s = yield* opened(
        { name: "Alice", chatName: "Alice" },
        { name: "Alice", is_user: false, mes: "Hello" },
      );

      s.click(Locator.attr("aria-label", "Chat menu"));
      s.fireDocument("keydown", { key: "Escape", editable: true }).expectIgnored();
      expect(s.get(Locator.attr("aria-label", "Chat menu")).attrs?.["aria-expanded"]).toBe("true");
      s.fireDocument("keydown", { key: "Escape" }).expectDefaultPrevented();
      expect(s.get(Locator.attr("aria-label", "Chat menu")).attrs?.["aria-expanded"]).toBe("false");
    }).pipe(Effect.scoped, Effect.runSync);

    Effect.gen(function* () {
      const note = { prompt: "", interval: 1, position: 1, depth: 4, role: 0 };
      const s = yield* HtmlScene.make(NotePanelNoDeps, {
        owner: { card: "Alice" },
        chat: "Morning",
        revision: "rev-1",
        note,
      });

      s.fireDocument("keydown", { key: "Escape", editable: true }).expectIgnored();
      expect(s.current.emitted).toEqual([]);

      s.fire(Locator.tag("textarea"), "input", { value: "Keep it raining." });
      expect(s.subscriptions).toEqual([]);
      expect(s.current.emitted).toEqual([]);

      s.click(Locator.text("Discard"));
      s.fireDocument("keydown", { key: "Escape" })
        .expectDefaultPrevented()
        .emitted({ _tag: "RequestedClose" });
    }).pipe(Effect.scoped, Effect.runSync);

    Effect.gen(function* () {
      const s = yield* HtmlScene.make(SummaryPanelNoDeps, {
        owner: { card: "Alice" },
        chat: "Morning",
      });
      s.loaded("summary", { summary: "Old summary.", index: 2, revision: "rev-1" }).loaded(
        "settings",
        {},
      );

      s.fireDocument("keydown", { key: "Escape", editable: true }).expectIgnored();
      expect(s.current.emitted).toEqual([]);

      s.fire(Locator.tag("textarea"), "input", { value: "Edited summary." });
      expect(s.subscriptions).toEqual([]);
      expect(s.current.emitted).toEqual([]);

      s.click(Locator.text("Discard"));
      s.fireDocument("keydown", { key: "Escape" })
        .expectDefaultPrevented()
        .emitted({ _tag: "RequestedClose" });
    }).pipe(Effect.scoped, Effect.runSync);
  });
});

describe("the name a character goes by in a chat", () => {
  const read = (data: Record<string, unknown>) => {
    const server = Layer.succeed(
      HttpClient.HttpClient,
      HttpClient.make((request) =>
        Effect.succeed(
          HttpClientResponse.fromWeb(request, Response.json({ stem: "Inn", card: { data } })),
        ),
      ),
    );
    const taverne = Taverne.layer("http://taverne.test").pipe(Layer.provide(server));
    return ReadCharacter.get({ card: "Inn" }).pipe(
      Effect.provide(
        Layer.merge(ReadCharacter.layer.pipe(Layer.provide(taverne)), TestQuery.layer()),
      ),
      Effect.runPromise,
    );
  };

  it("is the nickname, or the card's name when that is missing or blank", async () => {
    const name = "The Haunted Inn";
    expect(await read({ name, nickname: " Mara " })).toMatchObject({ name, chatName: "Mara" });
    expect(await read({ name, nickname: "  " })).toMatchObject({ name, chatName: name });
    expect(await read({ name })).toMatchObject({ name, chatName: name });
  });

  it("is who the composer writes to and who replies, under the card's name in the header", () => {
    Effect.gen(function* () {
      const s = yield* opened(
        { name: "The Haunted Inn", chatName: "Mara" },
        { name: "The Haunted Inn", mes: "An old greeting." },
      );

      s.expect(Locator.attr("placeholder", "Message Mara…")).toHaveCount(1);
      s.expect(Locator.attr("title", "Edit The Haunted Inn")).toHaveCount(1);

      s.expect(Locator.text("Mara", { exact: true })).toHaveCount(0);
      s.click(Locator.attr("aria-label", "Regenerate"));
      s.expect(Locator.text("Mara", { exact: true })).toHaveCount(1);
      s.expectHas(StreamReply).resolve(StreamReply, ChatPageMessage.LostReply());
      for (const mount of collectMounts(s.view)) s.expectMount(mount);
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("clears a prior cache break notice when starting the next reply", () => {
    Effect.gen(function* () {
      const s = yield* opened({ name: "Alice", chatName: "Alice" }, { name: "Alice", mes: "Hi." });

      s.click(Locator.attr("aria-label", "Regenerate"));
      s.expectHas(StreamReply).resolve(
        StreamReply,
        ChatPageMessage.FinishedReply({
          revision: "rev-1",
          error: null,
          text: null,
          cacheBreak: "Prompt cache missed at section #2 (Main prompt changed).",
        }),
      );
      s.expect(
        Locator.text("Prompt cache missed at section #2 (Main prompt changed)."),
      ).toHaveCount(1);

      s.click(Locator.attr("aria-label", "Regenerate"));
      s.expect(
        Locator.text("Prompt cache missed at section #2 (Main prompt changed)."),
      ).toHaveCount(0);
      s.expectHas(StreamReply).resolve(StreamReply, ChatPageMessage.LostReply());
      for (const mount of collectMounts(s.view)) s.expectMount(mount);
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("hides message and chat costs until toggled on", () => {
    Effect.gen(function* () {
      const priced: Message = {
        name: "Alice",
        mes: "Hi.",
        extra: { usage: { prompt: 1000, cached: 500, completion: 50, cost: 0.0042 } },
      };
      const s = yield* opened({ name: "Alice", chatName: "Alice" }, priced, {
        showCost: false,
        totalCost: 0.142,
      });

      s.expect(Locator.text("$0.0042", { exact: true })).toHaveCount(0);
      s.expect(Locator.text("$0.14", { exact: true })).toHaveCount(0);

      s.click(Locator.attr("aria-label", "Chat menu"));
      s.click(Locator.text("Costs", { exact: true }))
        .expectHas(SwitchMessageLook)
        .resolve(SwitchMessageLook, ChatPageMessage.ChangedChat());

      s.loaded("look", {
        look: "theme",
        show_thinking: true,
        show_internal_states: true,
        show_cost: true,
      });
      s.expect(Locator.text("$0.0042", { exact: true })).toHaveCount(1);
      s.expect(Locator.text("$0.14", { exact: true })).toHaveCount(1);
    }).pipe(Effect.scoped, Effect.runSync);
  });
});
