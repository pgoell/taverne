/** @vitest-environment jsdom */
import { Router } from "@effect/ui";
import { Story } from "@effect/ui/testing";
import { Effect } from "effect";
import { describe, expect, it } from "vitest";
import { AppRoute } from "../../routes.ts";
import { CharacterMessage, DeleteCard, DuplicateCard } from "./actions.ts";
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

  it("ignores delete while a duplicate is already leaving", () => {
    Effect.gen(function* () {
      const s = yield* Story.make(CharacterPageNoDeps, { card: "Mira" });
      for (const query of ["card", "worlds", "extraWorlds", "media"] as const) s.keepPending(query);
      s.send(CharacterMessage.ClickedDelete());
      s.send(CharacterMessage.ClickedDuplicate())
        .expectHas(DuplicateCard.make({ card: "Mira", edits: {} }))
        .keepPending(DuplicateCard);
      expect(s.model.leaving).toBe("opening");
      s.send(CharacterMessage.ClickedDelete());
      expect(s.model).toMatchObject({ leaving: "opening", confirmingDelete: false });
      const push = Router.push(AppRoute, AppRoute.Character({ params: { card: "Mira (1)" } }));
      s.resolve(DuplicateCard, CharacterMessage.OpenedCard({ card: "Mira (1)" })).expectHas(push);
      s.resolve(push, "navigated");
    }).pipe(Effect.scoped, Effect.runSync);
  });
});
