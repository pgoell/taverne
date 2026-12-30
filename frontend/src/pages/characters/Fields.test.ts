/** @vitest-environment jsdom */
import { HtmlScene } from "@effect/ui/html/testing";
import { Locator } from "@effect/ui/testing";
import { Effect } from "effect";
import { describe, expect, it } from "vitest";
import type { CardData } from "../../queries/characters/ReadCard.ts";
import { CharacterMessage, SaveCard } from "./actions.ts";
import { CharacterPageNoDeps } from "./CharacterPage.ts";
import { worldOf, worldOptions } from "./Fields.ts";

const card = (extensions: unknown) => ({ extensions }) as unknown as CardData;

describe("worldOf", () => {
  it("prefers the draft's lorebook over the card's", () => {
    expect(worldOf(card({ world: "Eldoria" }), card({ world: "City of Brass" }))).toBe(
      "City of Brass",
    );
    expect(worldOf(card({ world: "Eldoria" }), card({ world: "" }))).toBe("");
  });

  it("falls back to the card, and to none when extensions is not an object", () => {
    expect(worldOf(card({ world: "Eldoria" }), {} as CardData)).toBe("Eldoria");
    expect(worldOf(card(["world"]), {} as CardData)).toBe("");
  });
});

describe("worldOptions", () => {
  const labels = (names: ReadonlyArray<string> | undefined, current: string) =>
    worldOptions(names, current).map((option) => option.label);

  it("shows the linked lorebook by its plain name while the list is unknown", () => {
    expect(labels(undefined, "Eldoria")).toEqual(["None", "Eldoria"]);
  });

  it("marks it missing once a loaded list lacks it", () => {
    expect(labels(["City of Brass"], "Eldoria")).toEqual([
      "None",
      "Eldoria (missing)",
      "City of Brass",
    ]);
  });

  it("lists it once when the list has it", () => {
    expect(labels(["City of Brass", "Eldoria"], "Eldoria")).toEqual([
      "None",
      "City of Brass",
      "Eldoria",
    ]);
  });
});

/** The boxes under the label that reads `text`. */
const labelled = (text: string): Locator.Locator =>
  Locator.inside(
    {
      description: `the label ${text}`,
      all: (root) =>
        Locator.all(root, Locator.tag("label")).filter((label) =>
          Locator.textOf(label).startsWith(text),
        ),
    },
    Locator.tag("input"),
  );

describe("the name in chat", () => {
  it("shows the card's nickname, and saves a change to it alone", () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(CharacterPageNoDeps, { card: "Inn" });
      s.loaded("card", { name: "The Haunted Inn", nickname: "Mara" })
        .loaded("worlds", { names: [], global: [] })
        .loaded("extraWorlds", { names: [] })
        .loaded("media", { forbid: false, allowed: [], forbidden: [] });
      const box = labelled("Name in chatWhat {{char}} becomes. Empty uses the name.");
      expect(s.get(box).props?.value).toBe("Mara");

      s.type(box, "");
      s.click("Save");

      const fields = { nickname: "" };
      s.expectHas(SaveCard.make({ card: "Inn", fields })).resolve(
        SaveCard,
        CharacterMessage.SucceededSave({ fields }),
      );
    }).pipe(Effect.scoped, Effect.runSync);
  });
});
