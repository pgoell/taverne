/** @vitest-environment jsdom */
import { Router } from "@effect/ui";
import { Story } from "@effect/ui/testing";
import { Effect } from "effect";
import { describe, expect, it } from "vitest";
import { AppRoute } from "../../routes.ts";
import { ImportWorld, RenameWorld, SaveWorld, WorldsMessage } from "./actions.ts";
import { WorldsPageNoDeps } from "./WorldsPage.ts";

const editedWorld = Effect.gen(function* () {
  const s = yield* Story.make(WorldsPageNoDeps, { name: "Realm" });
  s.loaded("worlds", { names: ["Realm"], global: [] });
  s.loaded("world", { entries: {} });
  s.send(WorldsMessage.ClickedAddEntry());
  expect(s.model.draft).not.toBeNull();
  return s;
});

describe("a lorebook with unsaved edits", () => {
  it("asks to save or discard before creating a new lorebook and keeps the typed name", () => {
    Effect.gen(function* () {
      const s = yield* editedWorld;
      s.send(WorldsMessage.UpdatedNewName({ text: "Second" }));
      s.send(WorldsMessage.SubmittedNewWorld());
      expect(s.model).toMatchObject({
        newName: "Second",
        nameError: "Save or discard your changes before creating a lorebook.",
        leaving: null,
      });
      s.send(WorldsMessage.ClickedDiscard());
      expect(s.model).toMatchObject({ draft: null, nameError: "" });
      s.send(WorldsMessage.SubmittedNewWorld()).expectHas(
        SaveWorld.make({ name: "Second", world: { entries: {} }, created: true }),
      );
      expect(s.model.leaving).toBe("opening");
      const push = Router.push(AppRoute, AppRoute.Worlds({ search: { name: "Second" } }));
      s.resolve(SaveWorld, WorldsMessage.OpenedWorld({ name: "Second" })).expectHas(push);
      s.resolve(push, "navigated");
      expect(s.model.leaving).toBe("opening");
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("asks to save or discard before importing a lorebook and resets leaving on open", () => {
    Effect.gen(function* () {
      const s = yield* editedWorld;
      const file = new File([JSON.stringify({ entries: {} })], "Realm.json", {
        type: "application/json",
      });
      s.send(WorldsMessage.ChoseImport({ files: [file] }));
      expect(s.model).toMatchObject({
        error: "Save or discard your changes before importing a lorebook.",
        leaving: null,
      });
      s.send(WorldsMessage.ClickedDiscard());
      s.send(WorldsMessage.ChoseImport({ files: [file] })).expectHas(ImportWorld.make({ file }));
      expect(s.model.leaving).toBe("opening");
      const push = Router.push(AppRoute, AppRoute.Worlds({ search: { name: "Realm" } }));
      s.resolve(ImportWorld, WorldsMessage.OpenedWorld({ name: "Realm" })).expectHas(push);
      s.resolve(push, "navigated");
      expect(s.model).toMatchObject({ leaving: null, draft: null });
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("closes rename mode when unsaved edits block renaming and drops ReadWorld during rename", () => {
    Effect.gen(function* () {
      const s = yield* editedWorld;
      s.send(WorldsMessage.ClickedStartRename());
      s.send(WorldsMessage.UpdatedRenameText({ text: "Kingdom" }));
      s.send(WorldsMessage.SubmittedRename());
      expect(s.model).toMatchObject({
        renaming: null,
        leaving: null,
        error: "Save or discard your changes before renaming.",
      });
      s.send(WorldsMessage.ClickedDiscard());
      s.send(WorldsMessage.ClickedStartRename());
      s.send(WorldsMessage.UpdatedRenameText({ text: "Kingdom" }));
      s.send(WorldsMessage.SubmittedRename()).expectHas(
        RenameWorld.make({ from: "Realm", to: "Kingdom" }),
      );
      expect(s.model.leaving).toBe("renaming");
      s.resolve(RenameWorld, WorldsMessage.FailedChange({ reason: "locked" }));
      expect(s.model).toMatchObject({ leaving: null, error: "locked" });
    }).pipe(Effect.scoped, Effect.runSync);
  });
});
