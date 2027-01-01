/** @vitest-environment jsdom */
import { Story } from "@effect/ui/testing";
import { Effect } from "effect";
import { describe, expect, it } from "vitest";
import { AssistantPageNoDeps } from "./AssistantPage.ts";
import { AskAssistant, AssistantMessage, SaveConversation } from "./actions.ts";
import { said, type Turn } from "./conversation.ts";

const question = said("May I ask?");
const answer: Turn = { role: "assistant", text: "Ask away.", calls: [], choices: [] };
const saving = (turns: ReadonlyArray<Turn>, base: string) =>
  SaveConversation.make({ scope: null, turns, base });
const savedAs = (revision: string) =>
  AssistantMessage.SucceededSaveConversation({ revision, merged: null });

/** An answer that has ended while the save of its question is still under way. */
const answered = Effect.gen(function* () {
  const s = yield* Story.make(AssistantPageNoDeps, {
    card: null,
    group: null,
    chat: null,
    world: null,
  });
  s.loaded("stored", { turns: [], revision: "rev-0" });
  for (const query of ["models", "connection"] as const) s.keepPending(query);
  s.send(AssistantMessage.ClickedSuggestion({ text: question.text }));
  s.expectHas(saving([question], "rev-0")).keepPending(SaveConversation);
  s.resolve(AskAssistant, AssistantMessage.ReceivedText({ text: answer.text }));
  s.send(AssistantMessage.EndedAnswer());
  return s;
});

describe("saves of the conversation", () => {
  it("sends the answer over the revision its question was saved as", () => {
    Effect.gen(function* () {
      const s = yield* answered;
      s.resolve(SaveConversation, savedAs("rev-1")).expectHas(saving([question, answer], "rev-1"));
      s.resolve(SaveConversation, savedAs("rev-2"));
      expect(s.model).toMatchObject({ revision: "rev-2", saving: false, unsaved: false });
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("keeps the answer when the saved question is read back before it", () => {
    Effect.gen(function* () {
      const s = yield* answered;
      s.loaded("stored", { turns: [question], revision: "rev-1" });
      expect(s.model.turns).toEqual([question, answer]);
      s.resolve(SaveConversation, savedAs("rev-1")).expectHas(saving([question, answer], "rev-1"));
      s.resolve(SaveConversation, savedAs("rev-2"));
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("still sends the answer when the save of its question failed", () => {
    Effect.gen(function* () {
      const s = yield* answered;
      s.resolve(SaveConversation, AssistantMessage.FailedSaveConversation({ reason: "offline" }));
      s.expectHas(saving([question, answer], "rev-0"));
      s.resolve(SaveConversation, savedAs("rev-1"));
      expect(s.model).toMatchObject({ saving: false, error: "" });
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("keeps an answer error when the follow-up save succeeds", () => {
    Effect.gen(function* () {
      const s = yield* Story.make(AssistantPageNoDeps, {
        card: null,
        group: null,
        chat: null,
        world: null,
      });
      s.loaded("stored", { turns: [], revision: "rev-0" });
      for (const query of ["models", "connection"] as const) s.keepPending(query);
      s.send(AssistantMessage.ClickedSuggestion({ text: question.text }));
      s.expectHas(saving([question], "rev-0")).keepPending(SaveConversation);
      s.resolve(AskAssistant, AssistantMessage.FailedAnswer({ reason: "provider down" }));
      s.resolve(SaveConversation, savedAs("rev-1"));
      expect(s.model.error).toBe("provider down");
      s.resolve(SaveConversation, savedAs("rev-2"));
      expect(s.model.error).toBe("provider down");
    }).pipe(Effect.scoped, Effect.runSync);
  });
});
