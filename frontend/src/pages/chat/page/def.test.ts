/** @vitest-environment jsdom */
import { type Mount, Router, type View } from "@effect/ui";
import { HtmlScene } from "@effect/ui/html/testing";
import { Locator, type Steps, Story, TestQuery } from "@effect/ui/testing";
import { Effect, Layer } from "effect";
import { HttpClient, HttpClientResponse } from "effect/http";
import { describe, expect, it } from "vitest";
import { Taverne } from "../../../api/Taverne.ts";
import { type Character, ReadCharacter } from "../../../queries/characters/ReadCharacter.ts";
import { AppRoute } from "../../../routes.ts";
import {
  ChatPageMessage,
  DeleteMessage,
  EditMessage,
  PickSwipe,
  SwitchMessageLook,
  WaitForUndo,
} from "../actions.ts";
import { ChatPageNoDeps } from "../ChatPage.ts";
import type { Picture } from "../extensions/caption/PictureRow.ts";
import { FocusAtEnd } from "../messages/Controls.ts";
import { formatCost, type Message, parentChatOf, usageBadge } from "../messages/Message.ts";
import { StreamReply } from "../messages/reply/Stream.ts";
import { closeOverlayKey, restored, sending } from "./def.ts";
import { ChatsPanelEvents } from "./panels/history/actions.ts";
import { ChatsPanel } from "./panels/history/ChatsPanel.ts";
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

describe("parentChatOf", () => {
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

const noteDefaults = { prompt: "", interval: 0, position: 1, depth: 4, role: 0 };
const alice = { name: "Alice", chatName: "Alice" };
const say = (mes: string): Message => ({ name: "Alice", mes });
const pageOf = (messages: ReadonlyArray<Message>, revision = "rev-1", totalCost?: number) => ({
  revision,
  total: messages.length,
  start: 0,
  messages,
  note: noteDefaults,
  ...(totalCost === undefined ? {} : { total_cost: totalCost }),
});

const loadChat = <S extends Steps.Steps<typeof ChatPageNoDeps>>(
  s: S,
  named: Pick<Character, "name" | "chatName">,
  message: Message,
  options?: { readonly showCost?: boolean; readonly totalCost?: number },
) =>
  s
    .loaded("chats", [
      {
        name: "Morning",
        messages: 1,
        last_date: "2026-12-29T15:00:00Z",
        last_message: message.mes,
        size: "1 KB",
      },
    ])
    .loaded("page", pageOf([message], "rev-1", options?.totalCost))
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
    loadChat(s, named, message, options);
    for (const mount of collectMounts(s.view)) s.expectMount(mount);
    return s;
  });

describe("ChatPage keyboard subscriptions", () => {
  it("handles both search and swipe shortcuts through one document keydown subscription", () => {
    Effect.gen(function* () {
      const s = yield* opened(alice, {
        name: "Alice",
        is_user: false,
        mes: "Second greeting",
        swipes: ["First greeting", "Second greeting"],
        swipe_id: 1,
      });

      expect(s.subscriptions).toEqual(['@effect/ui/html/document:"keydown"']);

      s.fireDocument("keydown", { key: "f", ctrl: true }).expectDefaultPrevented();
      expect(s.get(Locator.attr("aria-label", "Search in chat")).attrs?.["aria-pressed"]).toBe(
        "true",
      );

      s.fireDocument("keydown", { key: "ArrowLeft", editable: true }).expectIgnored();

      s.fireDocument("keydown", { key: "ArrowLeft" })
        .expectDefaultPrevented()
        .expectHas(PickSwipe)
        .resolve(PickSwipe, ChatPageMessage.SucceededSwipe({ revision: "rev-2" }));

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
      const s = yield* opened(alice, { name: "Alice", is_user: false, mes: "Hello" });

      s.click(Locator.attr("aria-label", "Chat menu"));
      s.fireDocument("keydown", { key: "Escape", editable: true }).expectIgnored();
      expect(s.get(Locator.attr("aria-label", "Chat menu")).attrs?.["aria-expanded"]).toBe("true");
      s.fireDocument("keydown", { key: "Escape" }).expectDefaultPrevented();
      expect(s.get(Locator.attr("aria-label", "Chat menu")).attrs?.["aria-expanded"]).toBe("false");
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
      const s = yield* opened(alice, { name: "Alice", mes: "Hi." });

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
      const s = yield* opened(alice, priced, {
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

describe("chat state safety", () => {
  const storyOf = (message: Message) =>
    Effect.gen(function* () {
      const s = yield* Story.make(ChatPageNoDeps, { owner: { card: "Alice" }, chat: "Morning" });
      loadChat(s, alice, message);
      return s;
    });

  it("pins revision on edit and preserves text when saving fails", () => {
    Effect.gen(function* () {
      const s = yield* opened(alice, say("Old"));
      s.click(Locator.attr("aria-label", "Edit")).expectMount(FocusAtEnd({}));
      s.type(Locator.attr("aria-label", "Message text"), "Revised text");
      s.loaded("page", pageOf([say("Changed remotely")], "rev-2"));
      const saveCmd = EditMessage.make({
        owner: { card: "Alice" },
        chat: "Morning",
        revision: "rev-1",
        index: 0,
        text: "Revised text",
      });
      s.click(Locator.text("Save", { exact: true })).expectHas(saveCmd);
      expect(s.get(Locator.text("Saving…", { exact: true })).attrs?.disabled).toBe("");
      expect(s.get(Locator.attr("aria-label", "Message text")).attrs?.disabled).toBe("");
      s.resolve(EditMessage, ChatPageMessage.FailedEdit({ reason: "stale revision" }));
      expect(s.get(Locator.attr("aria-label", "Message text")).attrs?.disabled).toBeUndefined();
      s.expect(Locator.text("stale revision")).toHaveCount(1);

      s.click(Locator.text("Save", { exact: true }))
        .expectHas(saveCmd)
        .resolve(EditMessage, ChatPageMessage.SucceededEdit());
      s.expect(Locator.attr("aria-label", "Message text")).toHaveCount(0);
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("aborts edit and delete when the active chat changes", () => {
    Effect.gen(function* () {
      const s = yield* storyOf(say("Old"));
      const evening = pageOf([say("Evening")], "rev-9");
      const owner = { card: "Alice" };
      s.send(ChatPageMessage.ClickedEdit({ index: 0, text: "Old" }));
      s.send(ChatPageMessage.UpdatedEdit({ text: "Draft edit" }));
      s.props({ owner, chat: "Evening" }).loaded("page", evening).loaded("remote", null);
      s.send(ChatPageMessage.SubmittedEdit()).expectNone();
      expect(s.model.editing).toBeNull();

      s.send(ChatPageMessage.ClickedDelete({ index: 0, from: false })).expectHas(WaitForUndo);
      const token = s.model.deleting?.token ?? 0;
      s.keepPending(WaitForUndo);
      s.props({ owner, chat: "Morning" })
        .loaded("page", { ...evening, revision: "rev-1" })
        .loaded("remote", null);
      s.resolve(
        WaitForUndo,
        ChatPageMessage.CompletedWaitForUndo({ index: 0, token, from: false }),
      ).expectNone();
      expect(s.model.deleting).toBeNull();
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("pins chat and revision during the delete undo window", () => {
    Effect.gen(function* () {
      const s = yield* storyOf(say("Bye"));
      s.send(ChatPageMessage.ClickedDelete({ index: 0, from: false }))
        .expectHas(WaitForUndo)
        .keepPending(WaitForUndo);
      s.loaded("page", pageOf([say("Updated")], "rev-2"));
      s.send(ChatPageMessage.ClickedDeleteNow())
        .expectHas(
          DeleteMessage.make({
            owner: { card: "Alice" },
            chat: "Morning",
            revision: "rev-1",
            index: 0,
            from: false,
          }),
        )
        .resolve(DeleteMessage, ChatPageMessage.ChangedChat());
      s.resolve(
        WaitForUndo,
        ChatPageMessage.CompletedWaitForUndo({ index: 0, token: 0, from: false }),
      ).expectNone();
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("restores unsent draft and picture with a notice on LostReply before SavedMessage", () => {
    Effect.gen(function* () {
      const s = yield* storyOf(say("Hi."));
      s.send(ChatPageMessage.UpdatedDraft({ text: "Don't lose this", caret: 15 }));
      s.send(ChatPageMessage.AttachedPicture({ url: door.url, kind: "image" }));
      s.send(ChatPageMessage.SubmittedDraft())
        .expectHas(StreamReply)
        .resolve(StreamReply, ChatPageMessage.LostReply());
      expect(s.model.draft).toBe("Don't lose this");
      expect(s.model.picture).toEqual(door);
      expect(s.model.notice).not.toBe("");
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("guards against rapid PickedSwipe until ReadChat advances or the call fails", () => {
    Effect.gen(function* () {
      const swiped = (swipe_id: number, mes: string): Message => ({
        name: "Alice",
        is_user: false,
        mes,
        swipes: ["First", "Second", "Third"],
        swipe_id,
      });
      const s = yield* opened(alice, swiped(2, "Third"));
      s.fireDocument("keydown", { key: "ArrowLeft" })
        .expectDefaultPrevented()
        .expectHas(PickSwipe)
        .keepPending(PickSwipe);
      s.fireDocument("keydown", { key: "ArrowLeft" }).expectIgnored();
      expect(s.get(Locator.attr("aria-label", "Send")).attrs?.disabled).toBe("");
      expect(s.get(Locator.attr("aria-label", "Previous swipe")).attrs?.disabled).toBe("");
      s.resolve(PickSwipe, ChatPageMessage.SucceededSwipe({ revision: "rev-2" })).expectNone();
      s.fireDocument("keydown", { key: "ArrowLeft" }).expectIgnored();
      s.loaded("page", pageOf([swiped(1, "Second")], "rev-2"));
      s.fireDocument("keydown", { key: "ArrowLeft" })
        .expectDefaultPrevented()
        .expectHas(PickSwipe)
        .resolve(PickSwipe, ChatPageMessage.FailedSwipe({ reason: "conflict" }));
      s.fireDocument("keydown", { key: "ArrowLeft" })
        .expectDefaultPrevented()
        .expectHas(PickSwipe)
        .resolve(PickSwipe, ChatPageMessage.SucceededSwipe({ revision: "rev-3" }));
    }).pipe(Effect.scoped, Effect.runSync);
  });
});
