import type { Page } from "@playwright/test";
import { cardOf, seedCharacter } from "../harness/seed.ts";
import { expect, test } from "../harness/test.ts";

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

test("creating a character opens it", async ({ page }) => {
  await page.goto("/characters/new");
  await page.getByRole("textbox", { name: "Name", exact: true }).fill("Mira");
  const created = page.waitForResponse(
    (answer) => answer.request().method() === "POST" && answer.status() === 201,
  );
  await page.getByRole("button", { name: "Create character" }).click();
  await created;
  await expect(page).toHaveURL("/characters/Mira", { timeout: 3_000 });
});

test("duplicating a character with unsaved edits opens the copy", async ({ page, taverne }) => {
  await page.goto(`/characters/${await seedCharacter(taverne, "Mira")}`);
  await description(page).fill("Mira sold the inn.");
  const copied = page.waitForResponse(
    (answer) => answer.url().endsWith("/duplicate") && answer.ok(),
  );
  await page.getByRole("button", { name: "Duplicate" }).click();
  const { stem } = (await (await copied).json()) as { stem: string };
  expect(stem).not.toBe("Mira");
  await expect(page).toHaveURL(`/characters/${encodeURIComponent(stem)}`);
  await expect(description(page)).toHaveValue("Mira sold the inn.");
  const original = await taverne.api<{ card: { data: { description: string } } }>(
    "GET",
    "/characters/Mira",
  );
  expect(original.card.data.description).toBe("Mira keeps the inn.");
});

test("deleting a character with unsaved edits goes home", async ({ page, taverne }) => {
  await page.goto(`/characters/${await seedCharacter(taverne, "Mira")}`);
  await description(page).fill("Mira sold the inn.");
  await page.getByRole("button", { name: "Delete", exact: true }).click();
  const deleted = page.waitForResponse(
    (answer) => answer.request().method() === "DELETE" && answer.ok(),
  );
  await page.getByRole("button", { name: "Confirm", exact: true }).click();
  await deleted;
  await expect(page).toHaveURL("/", { timeout: 3_000 });
});

test("creating a group opens its chat", async ({ page, taverne }) => {
  await seedCharacter(taverne, "Mira");
  await page.goto("/groups/new");
  await page.getByRole("textbox", { name: "Name" }).fill("The inn");
  await page.getByRole("button", { name: "Add Mira" }).click();
  await page.getByRole("button", { name: "Create group" }).click();
  await expect(page).toHaveURL(/\/group\/.+\?chat=/);
});

test("deleting a group with unsaved edits goes home", async ({ page, taverne }) => {
  await seedCharacter(taverne, "Mira");
  const { id } = await taverne.api<{ id: string }>("POST", "/groups", {
    name: "The inn",
    members: ["Mira.png"],
  });
  await page.goto(`/groups/${id}`);
  await page.getByRole("textbox", { name: "Name" }).fill("The old inn");
  await page.getByRole("button", { name: "Delete" }).click();
  await page.getByRole("button", { name: "Confirm delete" }).click();
  await expect(page).toHaveURL("/");
});
