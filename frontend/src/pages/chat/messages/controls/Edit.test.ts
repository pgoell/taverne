/** @vitest-environment jsdom */
import { Story } from "@effect/ui/testing";
import { Effect } from "effect";
import { describe, expect, it } from "vitest";
import { ChatPageMessage, EditMessage } from "../../actions.ts";
import { ChatPageNoDeps } from "../../ChatPage.ts";
import type { Message } from "../Message.ts";

const owner = { card: "Alice" };
const said = (mes: string, send_date = "2026-12-29T15:00:00Z"): Message => ({
  name: "Alice",
  mes,
  send_date,
});
const pageOf = (messages: ReadonlyArray<Message>, revision: string) => ({
  revision,
  total: messages.length,
  start: 0,
  messages,
  note: { prompt: "", interval: 0, position: 1, depth: 4, role: 0 },
});
const saving = (revision: string) =>
  EditMessage.make({ owner, chat: "Morning", revision, index: 0, text: "Mine" });
const refused = ChatPageMessage.FailedEdit({ reason: "stale" });

/** A chat whose first message is being edited into "Mine", on a page read at `rev-1`. */
const editing = Effect.gen(function* () {
  const s = yield* Story.make(ChatPageNoDeps, { owner, chat: "Morning" });
  s.loaded("page", pageOf([said("Old")], "rev-1"));
  for (const query of [
    "chats",
    "character",
    "personas",
    "media",
    "look",
    "display",
    "captioning",
    "commands",
    "remote",
  ] as const)
    s.keepPending(query);
  s.send(ChatPageMessage.ClickedEdit({ index: 0, text: "Old" }));
  s.send(ChatPageMessage.UpdatedEdit({ text: "Mine" }));
  return s;
});

describe("an edit whose save is refused", () => {
  it("saves at the new revision when the page moved on before the refusal", () => {
    Effect.gen(function* () {
      const s = yield* editing;
      s.loaded("page", pageOf([said("Theirs")], "rev-2"));
      s.send(ChatPageMessage.SubmittedEdit()).expectHas(saving("rev-1"));
      expect(s.model.editing?.saving).toBe(true);
      s.resolve(EditMessage, refused);
      expect(s.model.editing).toMatchObject({ text: "Mine", saving: false });
      expect(s.model.notice).toContain("The chat changed");
      s.send(ChatPageMessage.SubmittedEdit())
        .expectHas(saving("rev-2"))
        .resolve(EditMessage, ChatPageMessage.SucceededEdit());
      expect(s.model.editing).toBeNull();
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("saves at the new revision when the page moves on after the refusal", () => {
    Effect.gen(function* () {
      const s = yield* editing;
      s.send(ChatPageMessage.SubmittedEdit())
        .expectHas(saving("rev-1"))
        .resolve(EditMessage, refused);
      expect(s.model.notice).toBe("stale");
      s.loaded("page", pageOf([said("Theirs")], "rev-2"));
      expect(s.model.notice).toContain("The chat changed");
      s.send(ChatPageMessage.SubmittedEdit())
        .expectHas(saving("rev-2"))
        .resolve(EditMessage, ChatPageMessage.SucceededEdit());
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("moves its text to the composer rather than over another message", () => {
    Effect.gen(function* () {
      const s = yield* editing;
      s.send(ChatPageMessage.SubmittedEdit()).resolve(EditMessage, refused);
      s.loaded("page", pageOf([said("Next", "2026-12-29T16:00:00Z")], "rev-2"));
      expect(s.model).toMatchObject({ editing: null, draft: "Mine" });
      expect(s.model.notice).toContain("replaced or deleted");
    }).pipe(Effect.scoped, Effect.runSync);
  });
});
