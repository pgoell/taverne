import { describe, expect, it } from "vitest";
import { leavingFor, type Press } from "./Unsaved.ts";

const base = "http://taverne.test/characters/Ada";

const press = (fields: Partial<Press> = {}): Press => ({
  button: 0,
  modified: false,
  href: "/worlds?name=Lore",
  target: null,
  download: false,
  ...fields,
});

describe("leavingFor", () => {
  it("reads the path, search and hash of an in-app link", () => {
    expect(leavingFor(press(), base)).toBe("/worlds?name=Lore");
    expect(leavingFor(press({ href: "/chat/Ada#last" }), base)).toBe("/chat/Ada#last");
    expect(leavingFor(press({ href: "new" }), base)).toBe("/characters/new");
  });

  it("leaves a press the browser handles itself", () => {
    expect(leavingFor(press({ button: 1 }), base)).toBeUndefined();
    expect(leavingFor(press({ modified: true }), base)).toBeUndefined();
    expect(leavingFor(press({ download: true }), base)).toBeUndefined();
    expect(leavingFor(press({ target: "_blank" }), base)).toBeUndefined();
    expect(leavingFor(press({ href: null }), base)).toBeUndefined();
  });

  it("follows a link that stays in this tab", () => {
    expect(leavingFor(press({ target: "_self" }), base)).toBe("/worlds?name=Lore");
    expect(leavingFor(press({ target: "" }), base)).toBe("/worlds?name=Lore");
  });

  it("leaves a link to another site", () => {
    expect(leavingFor(press({ href: "https://example.com/worlds" }), base)).toBeUndefined();
    expect(leavingFor(press({ href: "mailto:someone@example.com" }), base)).toBeUndefined();
  });
});
