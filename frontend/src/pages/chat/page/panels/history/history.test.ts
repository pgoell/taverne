/** @vitest-environment jsdom */
import type { Mount, View } from "@effect/ui";
import { HtmlScene } from "@effect/ui/html/testing";
import { Locator } from "@effect/ui/testing";
import { Effect } from "effect";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Chats_Summary } from "../../../../../api/generated.ts";
import {
  ChatsPanelEvents,
  ChatsPanelMessage,
  DeleteListedChat,
  RenameListedChat,
  StartChat,
} from "./actions.ts";
import { ChatsPanelNoDeps } from "./ChatsPanel.ts";
import {
  filterAndSortChats,
  groupByRecency,
  headerChatLabel,
  parseChatName,
  previewText,
  timeBucket,
} from "./format.ts";

const now = new Date(2026, 11, 30, 12, 0, 0).getTime();

const chat = (over: Partial<Chats_Summary> & { readonly name: string }): Chats_Summary => ({
  size: "4.2KB",
  messages: 10,
  last_message: '*She smiles.* "Hello there."',
  last_date: new Date(2026, 11, 30, 10, 0, 0).toISOString(),
  ...over,
});

describe("parseChatName and headerChatLabel", () => {
  it("strips the owner prefix and formats taverne and SillyTavern timestamps", () => {
    expect(parseChatName("Alice - 2026-12-29@15h04m00s", "Alice", now)).toEqual({
      title: "Dec 29, 15:04",
      fork: null,
      generated: true,
    });
    expect(parseChatName("Alice - 2025-05-03 @9h 5m 12s 401ms", "Alice", now)).toEqual({
      title: "May 3, 2025",
      fork: null,
      generated: true,
    });
  });

  it("keeps custom chat names and extracts branch or checkpoint tags", () => {
    expect(parseChatName("Tavern Arc", "Alice", now)).toEqual({
      title: "Tavern Arc",
      fork: null,
      generated: false,
    });
    expect(parseChatName("Alice - 2026-12-29@15h04m00s - Branch #2", "Alice", now)).toEqual({
      title: "Dec 29, 15:04",
      fork: { kind: "Branch", number: 2 },
      generated: true,
    });
    expect(headerChatLabel("Tavern Arc - Checkpoint #1", "Alice", now)).toBe(
      "Checkpoint #1 - Tavern Arc",
    );
    expect(headerChatLabel(undefined, "Alice", now)).toBe("Chats");
  });
});

describe("previewText, timeBucket, and filterAndSortChats", () => {
  it("clears SillyTavern empty placeholders and collapses whitespace", () => {
    expect(previewText("[The chat is empty]")).toBe("");
    expect(previewText("[The message is empty]")).toBe("");
    expect(previewText("  Hello\n  world  ")).toBe("Hello world");
  });

  it("buckets timestamps into Today, Yesterday, This week, This month, and Earlier", () => {
    const day = 24 * 60 * 60 * 1000;
    expect(timeBucket(now - 60_000, now)).toBe("Today");
    expect(timeBucket(now - day, now)).toBe("Yesterday");
    expect(timeBucket(now - 4 * day, now)).toBe("This week");
    expect(timeBucket(now - 15 * day, now)).toBe("This month");
    expect(timeBucket(now - 60 * day, now)).toBe("Earlier");
  });

  it("filters by title or last message and sorts by recency, length, or name", () => {
    const items = [
      chat({
        name: "Forest Quest",
        messages: 50,
        last_message: "The lantern flickers.",
        last_date: new Date(2026, 11, 20, 12, 0, 0).toISOString(),
      }),
      chat({
        name: "Alice - 2026-12-30@09h00m00s",
        messages: 4,
        last_message: "Morning coffee.",
        last_date: new Date(2026, 11, 30, 9, 0, 0).toISOString(),
      }),
      chat({
        name: "Castle Siege",
        messages: 18,
        last_message: "Raise the drawbridge!",
        last_date: new Date(2026, 11, 29, 12, 0, 0).toISOString(),
      }),
    ];

    expect(filterAndSortChats(items, "Alice", "", "recent", now).map((c) => c.name)).toEqual([
      "Alice - 2026-12-30@09h00m00s",
      "Castle Siege",
      "Forest Quest",
    ]);
    expect(filterAndSortChats(items, "Alice", "", "messages", now).map((c) => c.name)).toEqual([
      "Forest Quest",
      "Castle Siege",
      "Alice - 2026-12-30@09h00m00s",
    ]);
    expect(filterAndSortChats(items, "Alice", "", "name", now).map((c) => c.name)).toEqual([
      "Castle Siege",
      "Alice - 2026-12-30@09h00m00s",
      "Forest Quest",
    ]);
    expect(filterAndSortChats(items, "Alice", "lantern", "recent", now).map((c) => c.name)).toEqual(
      ["Forest Quest"],
    );
    expect(
      groupByRecency(filterAndSortChats(items, "Alice", "", "recent", now), now).map(
        (g) => g.bucket,
      ),
    ).toEqual(["Today", "Yesterday", "This month"]);
  });
});

const collectMounts = (node: View.Node<unknown, unknown>, found: Array<Mount.Any> = []) => {
  if (node._tag === "Element") {
    if (node.mount !== undefined) found.push(node.mount);
    for (const child of node.children) collectMounts(child, found);
  }
  return found;
};

describe("ChatsPanel", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(now);
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  const sampleChats: ReadonlyArray<Chats_Summary> = [
    chat({
      name: "Alice - 2026-12-30@09h00m00s",
      messages: 12,
      last_message: "See you at the harbor.",
      last_date: new Date(2026, 11, 30, 9, 0, 0).toISOString(),
    }),
    chat({
      name: "Old Tavern",
      messages: 45,
      last_message: "The bard tuned his lute.",
      last_date: new Date(2026, 11, 10, 12, 0, 0).toISOString(),
    }),
  ];

  const makeProps = () => ({
    owner: { card: "Alice" } as const,
    ownerName: "Alice",
    activeChat: "Alice - 2026-12-30@09h00m00s",
    activeRevision: "rev-1",
    chats: sampleChats,
    greetings: ["First greeting", "Alternate tavern opening"],
    busy: false,
  });

  it("supports quick new chat and custom named new chat with an alternate greeting", () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(ChatsPanelNoDeps, makeProps());

      s.click(Locator.attr("title", "Start a new chat"))
        .expectHas(StartChat.make({ owner: { card: "Alice" }, name: null, greeting: 0 }))
        .resolve(StartChat, ChatsPanelMessage.SucceededStartChat({ chat: "Fresh" }))
        .emitted(ChatsPanelEvents.Created({ chat: "Fresh" }));

      s.click(Locator.attr("aria-label", "New chat options"));
      s.fire(Locator.attr("aria-label", "New chat name"), "input", { value: "Forest arc" });
      s.click(Locator.text("Alternate #1"));
      s.submit(Locator.tag("form"))
        .expectHas(StartChat.make({ owner: { card: "Alice" }, name: "Forest arc", greeting: 1 }))
        .resolve(StartChat, ChatsPanelMessage.SucceededStartChat({ chat: "Forest arc" }))
        .emitted(ChatsPanelEvents.Created({ chat: "Forest arc" }));
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("renames and deletes both old chats in place and active chats with navigation events", () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(ChatsPanelNoDeps, makeProps());

      s.click(Locator.attr("aria-label", "Rename Old Tavern"));
      for (const mount of collectMounts(s.view)) s.expectMount(mount);
      s.fire(Locator.attr("aria-label", "Chat name"), "input", { value: "Quiet Inn" });
      s.submit(Locator.tag("form"))
        .expectHas(
          RenameListedChat.make({
            owner: { card: "Alice" },
            chat: "Old Tavern",
            name: "Quiet Inn",
            revision: null,
          }),
        )
        .resolve(
          RenameListedChat,
          ChatsPanelMessage.SucceededRenameChat({ oldName: "Old Tavern", newName: "Quiet Inn" }),
        );
      expect(s.current.emitted).toEqual([]);

      s.click(Locator.attr("aria-label", "Delete Old Tavern"));
      s.click(Locator.attr("aria-label", "Confirm delete"))
        .expectHas(
          DeleteListedChat.make({
            owner: { card: "Alice" },
            chat: "Old Tavern",
            revision: null,
          }),
        )
        .resolve(DeleteListedChat, ChatsPanelMessage.SucceededDeleteChat({ chat: "Old Tavern" }));
      expect(s.current.emitted).toEqual([]);

      s.click(Locator.attr("aria-label", "Rename Dec 30, 09:00"));
      for (const mount of collectMounts(s.view)) s.expectMount(mount);
      s.fire(Locator.attr("aria-label", "Chat name"), "input", { value: "Harbor Arc" });
      s.submit(Locator.tag("form"))
        .expectHas(
          RenameListedChat.make({
            owner: { card: "Alice" },
            chat: "Alice - 2026-12-30@09h00m00s",
            name: "Harbor Arc",
            revision: "rev-1",
          }),
        )
        .resolve(
          RenameListedChat,
          ChatsPanelMessage.SucceededRenameChat({
            oldName: "Alice - 2026-12-30@09h00m00s",
            newName: "Harbor Arc",
          }),
        )
        .emitted(ChatsPanelEvents.RenamedActive({ chat: "Harbor Arc" }));

      s.click(Locator.attr("aria-label", "Delete Dec 30, 09:00"));
      s.click(Locator.attr("aria-label", "Confirm delete"))
        .expectHas(
          DeleteListedChat.make({
            owner: { card: "Alice" },
            chat: "Alice - 2026-12-30@09h00m00s",
            revision: "rev-1",
          }),
        )
        .resolve(
          DeleteListedChat,
          ChatsPanelMessage.SucceededDeleteChat({ chat: "Alice - 2026-12-30@09h00m00s" }),
        )
        .emitted(ChatsPanelEvents.DeletedActive());
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("picks message search hits and unwinds Escape before closing", () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(ChatsPanelNoDeps, makeProps());

      s.fire(Locator.attr("aria-label", "Filter chats or search messages"), "input", {
        value: "lute",
      });
      s.loaded("hits", [
        {
          card: "Alice",
          group: null,
          chat: "Old Tavern",
          message: 17,
          text: "The bard tuned his lute by the fire.",
        },
      ]);
      s.click(Locator.attr("title", "Old Tavern - message #17")).emitted(
        ChatsPanelEvents.Picked({ chat: "Old Tavern", at: 17 }),
      );

      s.click(Locator.attr("aria-label", "New chat options"));
      s.fireDocument("keydown", { key: "Escape" }).expectDefaultPrevented();
      expect(s.get(Locator.attr("aria-label", "New chat options")).attrs?.["aria-expanded"]).toBe(
        "false",
      );

      s.fireDocument("keydown", { key: "Escape" })
        .expectDefaultPrevented()
        .emitted(ChatsPanelEvents.RequestedClose());
    }).pipe(Effect.scoped, Effect.runSync);
  });
});
