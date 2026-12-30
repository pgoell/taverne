import { describe, expect, it } from "vitest";
import type { Personas_Listed, Personas_Shown } from "../../../api/generated.ts";
import type { Message } from "../messages/Message.ts";
import {
  initialsOf,
  lockedPersona,
  personaFor,
  personaNameOf,
  userNameOf,
  userPicture,
} from "./Persona.ts";

const persona = (avatar: string, name?: string): Personas_Shown =>
  ({ avatar, ...(name === undefined ? {} : { name }) }) as Personas_Shown;

const listed = (fields: Partial<Personas_Listed>): Personas_Listed =>
  ({ personas: [], ...fields }) as Personas_Listed;

const said = (fields: Partial<Message>): Message => ({
  name: "Ada",
  is_user: true,
  mes: "Hello.",
  ...fields,
});

describe("lockedPersona", () => {
  it("reads the avatar out of chat_metadata", () => {
    expect(lockedPersona({ chat_metadata: { persona: "ada.png" } })).toBe("ada.png");
  });

  it("has none for a header that carries none", () => {
    expect(lockedPersona(undefined)).toBe(null);
    expect(lockedPersona({})).toBe(null);
    expect(lockedPersona({ chat_metadata: {} })).toBe(null);
  });

  it("has none for an empty or hand-edited value", () => {
    expect(lockedPersona({ chat_metadata: { persona: "" } })).toBe(null);
    expect(lockedPersona({ chat_metadata: { persona: 7 } })).toBe(null);
    expect(lockedPersona({ chat_metadata: { persona: null } })).toBe(null);
  });
});

describe("personaFor", () => {
  const all = listed({
    personas: [persona("ada.png", "Ada"), persona("zoe.png", "Zoe"), persona("kit.png", "Kit")],
    default: "zoe.png",
    active: "kit.png",
  });

  it("takes the persona locked to the chat", () => {
    expect(personaFor(all, "ada.png")?.avatar).toBe("ada.png");
  });

  it("falls back to the default persona when the chat locks none", () => {
    expect(personaFor(all, null)?.avatar).toBe("zoe.png");
  });

  it("falls back to the default when the locked persona is gone", () => {
    expect(personaFor(all, "gone.png")?.avatar).toBe("zoe.png");
  });

  it("falls back to the selected persona when there is no default", () => {
    const none = listed({ personas: all.personas, active: "kit.png" });
    expect(personaFor(none, null)?.avatar).toBe("kit.png");
  });

  it("has none before the personas are read, and none when there are none", () => {
    expect(personaFor(undefined, "ada.png")).toBe(undefined);
    expect(personaFor(listed({ default: "ada.png" }), null)).toBe(undefined);
  });
});

describe("personaNameOf", () => {
  it("names the persona, the picture file, or the user", () => {
    expect(personaNameOf(persona("ada.png", "Ada"))).toBe("Ada");
    expect(personaNameOf(persona("ada.png", ""))).toBe("ada.png");
    expect(personaNameOf(persona("ada.png"))).toBe("ada.png");
    expect(personaNameOf(undefined)).toBe("You");
  });
});

describe("userNameOf", () => {
  it("writes under the persona's name, or the server's default without one", () => {
    expect(userNameOf(persona("ada.png", "Ada"))).toBe("Ada");
    expect(userNameOf(undefined)).toBe("User");
  });
});

describe("initialsOf", () => {
  it("takes the first letter of the first two words", () => {
    expect(initialsOf("Ada Lovelace")).toBe("AL");
    expect(initialsOf("ada")).toBe("A");
    expect(initialsOf("Ada Byron King")).toBe("AB");
    expect(initialsOf("")).toBe("");
  });
});

describe("userPicture", () => {
  const ada = persona("ada.png", "Ada");

  it("shows the chat's persona", () => {
    expect(userPicture(said({}), ada)).toBe("/api/personas/ada.png/thumbnail");
  });

  it("escapes the picture file in the URL", () => {
    expect(userPicture(said({}), persona("my persona.png"))).toBe(
      "/api/personas/my%20persona.png/thumbnail",
    );
  });

  it("shows the card a /sendas message names", () => {
    expect(userPicture(said({ original_avatar: "Seraphina" }), ada)).toBe(
      "/api/characters/Seraphina/thumbnail",
    );
  });

  it("shows no picture for a forced one taverne does not serve", () => {
    expect(userPicture(said({ force_avatar: "img/five.png" }), ada)).toBe(undefined);
  });

  it("shows no picture when no persona is resolved", () => {
    expect(userPicture(said({}), undefined)).toBe(undefined);
  });
});
