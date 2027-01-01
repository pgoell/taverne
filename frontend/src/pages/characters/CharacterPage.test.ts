/** @vitest-environment jsdom */
import { Story } from "@effect/ui/testing";
import { Effect } from "effect";
import { describe, expect, it } from "vitest";
import { CharacterMessage, DeleteCard } from "./actions.ts";
import { CharacterPageNoDeps } from "./CharacterPage.ts";

describe("a character with unsaved edits", () => {
  it("has them back when its delete is refused", () => {
    Effect.gen(function* () {
      const s = yield* Story.make(CharacterPageNoDeps, { card: "Mira" });
      for (const query of ["card", "worlds", "extraWorlds", "media"] as const) s.keepPending(query);
      s.send(CharacterMessage.UpdatedField({ key: "description", value: "Sold the inn." }));
      s.send(CharacterMessage.ClickedDelete());
      s.send(CharacterMessage.ClickedDelete()).expectHas(DeleteCard.make({ card: "Mira" }));
      expect(s.model.leaving).toBe("deleting");
      s.resolve(DeleteCard, CharacterMessage.FailedChange({ reason: "read-only" }));
      expect(s.model).toMatchObject({
        leaving: null,
        error: "read-only",
        draft: { description: "Sold the inn." },
      });
      for (const query of ["card", "extraWorlds"] as const) s.keepPending(query);
    }).pipe(Effect.scoped, Effect.runSync);
  });
});
