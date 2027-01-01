import { describe, expect, it } from "vitest";
import type { Controls, Shown } from "../../messages/controls/Controls.ts";
import { type Message, shownReasoning, shownText } from "../../messages/Message.ts";
import { asksForOne } from "./AutoTranslate.ts";

const reply = (extra?: Message["extra"]): Message => ({
  name: "Aqua",
  mes: "Bonjour.",
  ...(extra === undefined ? {} : { extra }),
});

const shown = (message: Message, stored = true): ReadonlyArray<Shown> => [
  { key: "0", index: 0, message, streaming: !stored, stored },
];

const controls = (busy = false): Controls => ({
  busy,
  last: 0,
  editing: null,
  forks: true,
  more: null,
  source: null,
  open: { card: "Aqua", chat: "today", revision: "r1" },
});

describe("what a message shows", () => {
  it("shows the translation over the message itself", () => {
    expect(shownText(reply({ display_text: "Good day." }))).toBe("Good day.");
    expect(shownText(reply())).toBe("Bonjour.");
  });

  it("shows the translated thoughts over the thoughts themselves", () => {
    const extra = { reasoning: "Je pense.", reasoning_display_text: "I think." };
    expect(shownReasoning(reply(extra))).toBe("I think.");
    expect(shownReasoning(reply({ reasoning: "Je pense." }))).toBe("Je pense.");
    expect(shownReasoning(reply())).toBe("");
  });
});

describe("asking about a new reply", () => {
  it("asks about the stored reply that holds no translation", () => {
    expect(asksForOne(shown(reply()), controls())).toBe(0);
  });

  it("asks nothing while a reply is still arriving", () => {
    expect(asksForOne(shown(reply()), controls(true))).toBeUndefined();
    expect(asksForOne(shown(reply(), false), controls())).toBeUndefined();
  });

  it("asks nothing about a message the user sent", () => {
    const sent: Message = { name: "You", is_user: true, mes: "Salut." };
    expect(asksForOne(shown(sent), controls())).toBeUndefined();
  });

  it("asks nothing about a reply that already holds a translation", () => {
    expect(asksForOne(shown(reply({ display_text: "Good day." })), controls())).toBeUndefined();
  });

  it("asks nothing about an empty chat", () => {
    expect(asksForOne([], controls())).toBeUndefined();
  });
});
