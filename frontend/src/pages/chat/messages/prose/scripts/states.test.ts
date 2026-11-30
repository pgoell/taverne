/** @vitest-environment jsdom */
import { describe, expect, it } from "vitest";
import { render } from "../Prose.ts";
import { type DisplayScript, display } from "./display.ts";

/** A tracker block as Hana's replies end with one. */
const states = `*Hana doesn't look up from the mat.* "You're blocking my light."

<!-- GFX_START -->
<internal_states>
<details>
  <summary>🎬 INTERNAL STATES (Turn: 19) </summary>

  <details>
    <summary>👤 NPC AGENDAS</summary>
    - <b>Hana</b> | Agenda: Finish the yoga session | (Step 2/3)
  </details>

<details><summary>💚 BONDS</summary><br>- <b>Hana</b> ↔ <b>David</b> | BOND: 0<br></details>

  <details><summary>🔫 CHEKHOV'S GUN</summary>- <b>Active:</b> None<br>- <b>Fired:</b> None</details>

</details>
</internal_states>
<!-- GFX_END -->`;

/** A preset's display script that draws the block as faintly tinted glass. */
const gfx: DisplayScript = {
  find: String.raw`/<internal_states>([\s\S]*?)<\/internal_states>/g`,
  replace:
    "<style>.gfx summary{background:rgba(74,144,226,0.15);color:#8ec5ff;text-transform:uppercase}" +
    " .gfx > details > summary{background:rgba(0,0,0,0.55);border-bottom:2px solid #4a90e2}</style>" +
    '<div class="gfx" style="background: rgba(10,14,26,0.85); border: 1px solid rgba(100,160,255,0.25)">$1</div>',
  trim: [],
  placement: [2],
  substitute: "none",
};

const shown = () => {
  const root = document.createElement("div");
  const text = display(
    states,
    { scripts: [gfx], char: "Hana", user: "David" },
    {
      placement: 2,
      depth: 0,
    },
  );
  root.innerHTML = render(text, "allowed").html;
  return root;
};

const sheet = () => shown().querySelector("style")?.textContent ?? "";

describe("Hana's internal states under a preset's display script", () => {
  it("keeps the faint blue tint of each heading a tint", () => {
    expect(sheet()).toContain(
      "var(--look-theme, color-mix(in oklab, var(--primary) 15%, transparent))",
    );
    expect(sheet()).not.toContain("background-color: var(--look-theme, var(--primary))");
  });

  it("leaves the headings' own light blue text, not a button's dark ink", () => {
    expect(sheet()).not.toContain("--primary-foreground");
    expect(sheet()).toContain("color-mix(in oklab, var(--primary) 75%, currentColor)");
  });

  it("keeps the frame's border as faint as written", () => {
    const frame = shown().querySelector<HTMLElement>(".custom-gfx");
    expect(frame?.getAttribute("style")).toContain(
      "color-mix(in oklab, var(--primary) 25%, transparent)",
    );
  });

  it("still nests every section under the tracker's heading", () => {
    const outer = shown().querySelector(".custom-gfx > details");
    expect(outer?.querySelector(":scope > summary")?.textContent).toContain("INTERNAL STATES");
    expect(outer?.querySelectorAll(":scope > details > summary")).toHaveLength(3);
  });
});
