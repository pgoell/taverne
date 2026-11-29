/** @vitest-environment jsdom */
import { describe, expect, it } from "vitest";
import { toHtml } from "./Prose.ts";

describe("toHtml", () => {
  it("wraps speech in q and actions in em", () => {
    expect(toHtml('*She smiles.* "Hello there."')).toBe(
      '<p><em>She smiles.</em> <q>"Hello there."</q></p>\n',
    );
  });

  it("keeps a quote open across emphasis and closes one left open", () => {
    expect(toHtml('"Wait, *please*, stay')).toBe('<p><q>"Wait, <em>please</em>, stay</q></p>\n');
  });

  it("shows raw HTML as text and drops script", () => {
    const html = toHtml('<img src=x onerror="alert(1)"> <script>alert(1)</script>');
    expect(html).not.toContain("<img");
    expect(html).not.toContain("<script");
    expect(html).toContain("&lt;img");
  });
});
