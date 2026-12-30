import { describe, expect, it } from "vitest";
import {
  answering,
  choiceOf,
  effectiveAfter,
  kept,
  linesOf,
  mergeConflictTurns,
  mergeRemoteTurns,
  type Proposal,
  said,
  scopeKeyOf,
  toAnswer,
  toChoice,
  withKeptExistingItems,
} from "./conversation.ts";
import { shownValue } from "./proposal/format.ts";

const proposal: Proposal = {
  id: "c2",
  target: { area: "character", card: "Bea" },
  title: "Bea",
  summary: "A sharper greeting.",
  fields: [
    { key: "first_mes", before: "Hello.", after: "What now?" },
    { key: "tags", before: ["drama"], after: ["noir"] },
  ],
};

const withProposal = () =>
  toAnswer([said("Sharpen her."), answering()], (turn) => ({
    ...turn,
    text: "Here is a sharper greeting.",
    choices: [choiceOf(proposal)],
  }));

describe("linesOf", () => {
  it("tells the model a proposal still waits along with its proposed field values", () => {
    const lines = linesOf(withProposal());
    expect(lines[0]).toEqual({ role: "user", text: "Sharpen her." });
    expect(lines[1]?.text).toContain("is waiting for the user.");
    expect(lines[1]?.text).toContain('first_mes="What now?"');
    expect(lines[1]?.text).toContain('tags="noir"');
  });

  it("tells the model which fields were written and the target id once applied", () => {
    const turns = toChoice(withProposal(), "c2", (choice) => ({
      ...choice,
      kept: ["first_mes"],
      appliedKeys: ["first_mes"],
      written: "Bea",
      standing: "applied",
    }));

    expect(linesOf(turns)[1]?.text).toContain("(target id: Bea)");
    expect(linesOf(turns)[1]?.text).toContain("Fields written: first_mes.");
  });

  it("leaves out an answer that has nothing in it yet", () => {
    expect(linesOf([said("Hi"), answering()])).toEqual([{ role: "user", text: "Hi" }]);
  });
});

describe("scopeKeyOf", () => {
  it("returns null for unscoped sessions and distinct keys per scope", () => {
    expect(scopeKeyOf({ card: null, group: null, chat: null, world: null })).toBeNull();
    expect(scopeKeyOf({ card: "Bea", group: null, chat: "Dock", world: null })).toBe(
      "card:Bea|chat:Dock",
    );
    expect(scopeKeyOf({ card: null, group: "g1", chat: "c1", world: null })).toBe(
      "group:g1|chat:c1",
    );
    expect(scopeKeyOf({ card: null, group: null, chat: null, world: "Harbour" })).toBe(
      "world:Harbour",
    );
  });
});

describe("choice helpers and sync merging", () => {
  it("keeps every field a new proposal changes", () => {
    expect(choiceOf(proposal).kept).toEqual(["first_mes", "tags"]);
  });

  it("merges existing list items back via withKeptExistingItems", () => {
    const updated = withKeptExistingItems(choiceOf(proposal), "tags");
    const tagsField = proposal.fields[1];
    expect(tagsField).toBeDefined();
    if (tagsField !== undefined) {
      expect(effectiveAfter(updated, tagsField)).toEqual(["drama", "noir"]);
    }
  });

  it("preserves local open-proposal toggles and edits when merging remote turns", () => {
    const remote = withProposal();
    const local = toChoice(remote, "c2", (choice) => ({
      ...choice,
      kept: ["first_mes"],
      edits: { first_mes: "Edited greeting." },
      error: "409 conflict",
    }));
    const merged = mergeRemoteTurns(local, remote);
    const choice = merged[1]?.choices[0];
    expect(choice?.kept).toEqual(["first_mes"]);
    expect(choice?.edits).toEqual({ first_mes: "Edited greeting." });
    expect(choice?.error).toBe("409 conflict");
  });

  it("preserves remote applied/dismissed status on save conflict", () => {
    const local = withProposal();
    const remote = toChoice(local, "c2", (choice) => ({
      ...choice,
      standing: "applied",
      written: "Bea",
    }));
    const merged = mergeConflictTurns(remote, local);
    expect(merged[1]?.choices[0]?.standing).toBe("applied");
    expect(merged[1]?.choices[0]?.written).toBe("Bea");
  });

  it("resets applying proposals back to open in kept()", () => {
    const applyingTurns = toChoice(withProposal(), "c2", (choice) => ({
      ...choice,
      standing: "applying",
    }));
    expect(kept(applyingTurns)[1]?.choices[0]?.standing).toBe("open");
  });
});

describe("shownValue", () => {
  it("puts each item of a list in its own paragraph", () => {
    expect(shownValue(["One.", "Two."])).toBe("One.\n\nTwo.");
  });
});
