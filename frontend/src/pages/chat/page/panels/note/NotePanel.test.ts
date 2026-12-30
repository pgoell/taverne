import { describe, expect, it } from "vitest";
import type { Note } from "../../../messages/Message.ts";
import { summary, withNumber } from "./NotePanel.ts";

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
