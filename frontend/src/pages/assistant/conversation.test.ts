import { describe, expect, it } from "vitest";
import {
  answering,
  choiceOf,
  linesOf,
  type Proposal,
  said,
  shownValue,
  toAnswer,
  toChoice,
} from "./conversation.ts";

const proposal: Proposal = {
  id: "c2",
  target: { area: "character", card: "Bea" },
  title: "Bea",
  summary: "A sharper greeting.",
  fields: [
    { key: "first_mes", before: "Hello.", after: "What now?" },
    { key: "tags", before: [], after: ["noir"] },
  ],
};

const withProposal = () =>
  toAnswer([said("Sharpen her."), answering()], (turn) => ({
    ...turn,
    text: "Here is a sharper greeting.",
    choices: [choiceOf(proposal)],
  }));

describe("linesOf", () => {
  it("tells the model a proposal still waits for the user", () => {
    expect(linesOf(withProposal())).toEqual([
      { role: "user", text: "Sharpen her." },
      {
        role: "assistant",
        text: "Here is a sharper greeting.\n\n[Your proposal for Bea: A sharper greeting. is waiting for the user.]",
      },
    ]);
  });

  it("tells the model which fields were written once applied", () => {
    const turns = toChoice(withProposal(), "c2", (choice) => ({
      ...choice,
      kept: ["first_mes"],
      standing: "applied",
    }));

    expect(linesOf(turns)[1]?.text).toContain("Fields written: first_mes.");
  });

  it("leaves out an answer that has nothing in it yet", () => {
    expect(linesOf([said("Hi"), answering()])).toEqual([{ role: "user", text: "Hi" }]);
  });
});

describe("choiceOf", () => {
  it("keeps every field a new proposal changes", () => {
    expect(choiceOf(proposal).kept).toEqual(["first_mes", "tags"]);
  });
});

describe("shownValue", () => {
  it("puts each item of a list in its own paragraph", () => {
    expect(shownValue(["One.", "Two."])).toBe("One.\n\nTwo.");
  });
});
