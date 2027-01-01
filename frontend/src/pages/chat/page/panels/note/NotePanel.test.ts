/** @vitest-environment jsdom */
import { HtmlScene } from "@effect/ui/html/testing";
import { Locator, Story } from "@effect/ui/testing";
import { Effect } from "effect";
import { describe, expect, it } from "vitest";
import type { Note } from "../../../messages/Message.ts";
import { NotePanelMessage, NotePanelNoDeps, SaveNote, summary, withNumber } from "./NotePanel.ts";

/** The note SillyTavern reads a chat that names none with. */
const defaults: Note = { prompt: "", interval: 1, position: 1, depth: 4, role: 0 };

const note = (over: Partial<Note>): Note => ({ ...defaults, prompt: "Rain.", ...over });

describe("withNumber", () => {
  it("sets the named field and leaves every other one alone", () => {
    expect(withNumber(defaults, "depth", 7)).toEqual({ ...defaults, depth: 7 });
    expect(withNumber(defaults, "interval", 3)).toEqual({ ...defaults, interval: 3 });
    expect(withNumber(defaults, "position", 2)).toEqual({ ...defaults, position: 2 });
    expect(withNumber(defaults, "role", 1)).toEqual({ ...defaults, role: 1 });
  });

  it("keeps the text, which no number message carries", () => {
    expect(withNumber(note({}), "depth", 2).prompt).toBe("Rain.");
  });
});

describe("summary", () => {
  it("says an empty note goes nowhere, whatever the other fields say", () => {
    expect(summary({ ...defaults, prompt: "   " })).toContain("empty");
  });

  it("says a frequency of zero or less keeps the note out", () => {
    expect(summary(note({ interval: 0 }))).toContain("keeps the note out");
    expect(summary(note({ interval: -1 }))).toContain("keeps the note out");
  });

  it("names the depth and the role for a note in the chat", () => {
    expect(summary(note({ interval: 1, position: 1, depth: 2, role: 1 }))).toBe(
      "It goes in every message you send, 2 messages from the end, as user.",
    );
  });

  it("counts one message from the end in the singular", () => {
    expect(summary(note({ position: 1, depth: 1 }))).toContain("1 message from the end");
  });

  it("names where it goes around the main prompt instead of a depth", () => {
    expect(summary(note({ interval: 3, position: 0 }))).toBe(
      "It goes in every 3 messages you send, after the main prompt.",
    );
  });

  it("keeps a position or role taverne knows no name for", () => {
    expect(summary(note({ position: 9 }))).toContain("position 9");
    expect(summary(note({ position: 1, role: 9 }))).toContain("role 9");
  });
});

describe("NotePanel revision and chat pinning", () => {
  it("pins the revision captured on first edit even if props advance before saving", () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(NotePanelNoDeps, {
        owner: { card: "Alice" },
        chat: "Morning",
        revision: "rev-1",
        note: defaults,
      });
      s.type(Locator.tag("textarea"), "Stay in the rain.");
      s.props({
        owner: { card: "Alice" },
        chat: "Morning",
        revision: "rev-2",
        note: { ...defaults, prompt: "Remote update" },
      });
      s.click(Locator.text("Save note", { exact: true }))
        .expectHas(
          SaveNote.make({
            owner: { card: "Alice" },
            chat: "Morning",
            revision: "rev-1",
            ...defaults,
            prompt: "Stay in the rain.",
          }),
        )
        .resolve(SaveNote, NotePanelMessage.SucceededSave());
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("saves a refused note at the chat's newer revision, after saying the chat moved", () => {
    Effect.gen(function* () {
      const props = { owner: { card: "Alice" }, chat: "Morning", note: defaults };
      const saving = (revision: string) =>
        SaveNote.make({
          owner: props.owner,
          chat: props.chat,
          revision,
          ...defaults,
          prompt: "Rain.",
        });
      const s = yield* HtmlScene.make(NotePanelNoDeps, { ...props, revision: "rev-1" });
      const save = () => s.click(Locator.text("Save note", { exact: true }));
      s.type(Locator.tag("textarea"), "Rain.");
      save()
        .expectHas(saving("rev-1"))
        .resolve(SaveNote, NotePanelMessage.FailedSave({ reason: "stale" }));
      s.expect(Locator.text("Save again to keep yours.")).toHaveCount(0);
      s.props({ ...props, revision: "rev-2" });
      s.expect(Locator.text("Save again to keep yours.")).toHaveCount(1);
      save().expectHas(saving("rev-2")).resolve(SaveNote, NotePanelMessage.SucceededSave());
      s.expect(Locator.text("Saved.")).toHaveCount(1);
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("aborts saving if the active chat changed after editing began", () => {
    Effect.gen(function* () {
      const s = yield* Story.make(NotePanelNoDeps, {
        owner: { card: "Alice" },
        chat: "Morning",
        revision: "rev-1",
        note: defaults,
      });
      s.send(NotePanelMessage.UpdatedPrompt({ text: "Morning note" }));
      s.props({
        owner: { card: "Alice" },
        chat: "Evening",
        revision: "rev-9",
        note: defaults,
      });
      s.send(NotePanelMessage.ClickedSave()).expectNone();
      expect(s.model.draft).toBeNull();
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("closes on Escape only outside editable fields and when no draft is unsaved", () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(NotePanelNoDeps, {
        owner: { card: "Alice" },
        chat: "Morning",
        revision: "rev-1",
        note: defaults,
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
  });
});
