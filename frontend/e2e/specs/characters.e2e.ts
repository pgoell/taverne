import type { Page } from "@playwright/test";
import { cardOf, seedCharacter } from "../harness/seed.ts";
import { expect, test } from "../harness/test.ts";

const BLOCKED =
  "the editor leaves while its Unsaved guard still blocks the Router, so it stays where it was";

const description = (page: Page) => page.getByRole("textbox", { name: /^Description/ });

test("an imported card opens in the editor and stands in the gallery", async ({ page }) => {
  await page.goto("/");
  await page.getByLabel("Import", { exact: true }).setInputFiles({
    name: "oren.json",
    mimeType: "application/json",
    buffer: Buffer.from(JSON.stringify(cardOf("Oren"))),
  });
  await expect(page).toHaveURL("/characters/Oren");
  await expect(description(page)).toHaveValue("Oren keeps the inn.");
  await page.goto("/");
  await expect(page.getByRole("link", { name: "Chat with Oren" })).toBeVisible();
});

test.fail(
  "creating a character opens it",
  { annotation: { type: "bug", description: BLOCKED } },
  async ({ page }) => {
    await page.goto("/characters/new");
    await page.getByRole("textbox", { name: "Name", exact: true }).fill("Mira");
    const created = page.waitForResponse(
      (answer) => answer.request().method() === "POST" && answer.status() === 201,
    );
    await page.getByRole("button", { name: "Create character" }).click();
    await created;
    await expect(page).toHaveURL("/characters/Mira", { timeout: 3_000 });
  },
);

test.fail(
  "duplicating a character with unsaved edits opens the copy",
  { annotation: { type: "bug", description: BLOCKED } },
  async ({ page, taverne }) => {
    await page.goto(`/characters/${await seedCharacter(taverne, "Mira")}`);
    await description(page).fill("Mira sold the inn.");
    const copied = page.waitForResponse(
      (answer) => answer.url().endsWith("/duplicate") && answer.ok(),
    );
    await page.getByRole("button", { name: "Duplicate" }).click();
    await copied;
    await expect(page).not.toHaveURL("/characters/Mira", { timeout: 3_000 });
  },
);

test.fail(
  "deleting a character with unsaved edits goes home",
  { annotation: { type: "bug", description: BLOCKED } },
  async ({ page, taverne }) => {
    await page.goto(`/characters/${await seedCharacter(taverne, "Mira")}`);
    await description(page).fill("Mira sold the inn.");
    await page.getByRole("button", { name: "Delete character" }).click();
    const deleted = page.waitForResponse(
      (answer) => answer.request().method() === "DELETE" && answer.ok(),
    );
    await page.getByRole("button", { name: "Click again to delete" }).click();
    await deleted;
    await expect(page).toHaveURL("/", { timeout: 3_000 });
  },
);
