import { describe, expect, it } from "vitest";
import { attachmentUrl, drafted } from "./PictureRow.ts";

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

describe("attachmentUrl", () => {
  it("serves an uploaded picture under the API", () => {
    expect(attachmentUrl("/user/images/Bea/1764000000000.png")).toBe(
      "/api/user/images/Bea/1764000000000.png",
    );
  });
});
