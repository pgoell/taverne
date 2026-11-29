import type { Html } from "@effect/ui/html";
import { describe, expect, it } from "vitest";
import { Snippet } from "./Snippet.ts";

const tag = (name: string) => ({
  class: () => ({ children: (text: string) => `<${name}>${text}</${name}>` }),
});
const h = { em: tag("em"), span: tag("span") } as unknown as Html.H<never>;

describe("Snippet", () => {
  it("marks closed actions and speech", () => {
    expect(Snippet(h, '*smiles* "Hi." Then **bold**.')).toEqual([
      "<em>smiles</em>",
      " ",
      '<span>"Hi."</span>',
      " Then bold.",
    ]);
  });

  it("leaves an unclosed action or quote as typed", () => {
    expect(Snippet(h, "*smiles softly")).toEqual(["*smiles softly"]);
    expect(Snippet(h, '*nods* *leans "Hello there')).toEqual([
      "<em>nods</em>",
      ' *leans "Hello there',
    ]);
  });
});
