import { describe, expect, it } from "vitest";
import type { Picture } from "../extensions/caption/PictureRow.ts";
import { restored, sending } from "./def.ts";

const door: Picture = { url: "/user/images/Bea/1.png", kind: "image", captioning: false };

describe("sending", () => {
  it("empties the composer and keeps what it held", () => {
    expect(sending({ draft: "hello", picture: door })).toEqual({
      draft: "",
      notice: "",
      picture: null,
      sent: { draft: "hello", picture: door },
    });
  });
});

describe("restored", () => {
  it("gives the text and the picture back when the send reached nothing", () => {
    expect(restored({ draft: "", picture: null, sent: { draft: "hello", picture: door } })).toEqual(
      { draft: "hello", picture: door, sent: null },
    );
  });

  it("leaves the composer alone once the chat holds the message", () => {
    expect(restored({ draft: "", picture: null, sent: null })).toEqual({
      draft: "",
      picture: null,
      sent: null,
    });
  });

  it("keeps what the person wrote or attached while the send was out", () => {
    expect(
      restored({ draft: "wait", picture: door, sent: { draft: "hello", picture: null } }),
    ).toEqual({ draft: "wait", picture: door, sent: null });
  });
});
