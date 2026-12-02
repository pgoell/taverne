import { describe, expect, it } from "vitest";
import { excerpt } from "./SearchPage.ts";

describe("excerpt", () => {
  it("splits around the first match, ignoring case", () => {
    expect(excerpt("This is my Glade, the heart", "glade")).toEqual([
      "This is my ",
      "Glade",
      ", the heart",
    ]);
  });

  it("cuts long text around the match and flattens line breaks", () => {
    const [before, hit, after] = excerpt(`${"a ".repeat(100)}oak\n\n${"b ".repeat(100)}`, "oak");
    expect(hit).toBe("oak");
    expect(before.startsWith("…")).toBe(true);
    expect(after.endsWith("…")).toBe(true);
    expect(after).not.toContain("\n");
  });
});
