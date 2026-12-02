import { describe, expect, it } from "vitest";
import { attachmentUrl, drafted, stillAttached } from "./PictureRow.ts";

describe("drafted", () => {
  it("takes the whole draft when the person has written nothing", () => {
    expect(drafted("   ", "[Ada sends Bea a picture of a door]")).toBe(
      "[Ada sends Bea a picture of a door]",
    );
  });

  it("goes on a line of its own under what the person wrote", () => {
    expect(drafted("Look at this.  ", "[a door]")).toBe("Look at this.\n[a door]");
  });
});

describe("stillAttached", () => {
  const first = "/user/images/Bea/1764000000000.png";
  const second = "/user/images/Bea/1764000009999.png";

  it("takes a caption for the picture the composer holds", () => {
    expect(stillAttached(first, first)).toBe(true);
  });

  it("ignores a caption for a picture that was replaced or dropped", () => {
    expect(stillAttached(second, first)).toBe(false);
    expect(stillAttached(undefined, first)).toBe(false);
  });

  it("takes a failure that names no picture, whatever is attached", () => {
    expect(stillAttached(first, null)).toBe(true);
    expect(stillAttached(undefined, null)).toBe(true);
  });
});

describe("attachmentUrl", () => {
  it("serves an uploaded picture under the API", () => {
    expect(attachmentUrl("/user/images/Bea/1764000000000.png")).toBe(
      "/api/user/images/Bea/1764000000000.png",
    );
  });
});
