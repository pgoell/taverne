import type { Page } from "@playwright/test";
import { seedCharacter } from "../harness/seed.ts";
import { expect, test } from "../harness/test.ts";

const NAMES = ["Ada", "Bea", "Cal", "Dee", "Eve", "Finn", "Gus", "Hal"];

/** The card on top, without the one that peeks out from under it. */
const top = (page: Page) => page.getByRole("main").getByRole("article");
const nameOf = async (page: Page) =>
  (await top(page).getByRole("heading", { level: 2 }).textContent()) ?? "";

test.beforeEach(async ({ page, taverne }) => {
  for (const name of NAMES) await seedCharacter(taverne, name);
  await page.goto("/discover");
  await expect(top(page)).toBeVisible();
});

test("passing a card raises the one under it without loading or drawing it again", async ({
  page,
}) => {
  const portraits: Array<string> = [];
  page.on("request", (request) => {
    const { pathname } = new URL(request.url());
    if (pathname.endsWith("/portrait")) portraits.push(pathname);
  });
  const passed: Array<string> = [];
  for (let swipe = 0; swipe < 4; swipe++) {
    const name = await nameOf(page);
    passed.push(name);
    const peek = await page.locator('main article[aria-hidden="true"]').elementHandle();
    const next = await peek?.$eval("h2", (heading) => heading.textContent);
    await page.getByRole("button", { name: "Pass (swipe left)" }).click();
    await expect(top(page).getByRole("heading", { level: 2 })).toHaveText(next ?? "");
    const raised = await top(page).elementHandle();
    expect(await raised?.evaluate((card, peek) => card === peek, peek)).toBe(true);
  }
  expect(new Set(passed).size).toBe(4);
  expect(portraits).toHaveLength(new Set(portraits).size);
});

test("a passed card comes back on undo, and a favourite is kept on the card", async ({
  page,
  taverne,
}) => {
  const first = await nameOf(page);
  await page.getByRole("button", { name: "Pass (swipe left)" }).click();
  await expect(top(page).getByRole("heading", { level: 2 })).not.toHaveText(first);
  await page.getByRole("button", { name: "Undo pass" }).click();
  await expect(top(page).getByRole("heading", { level: 2 })).toHaveText(first);

  await page.getByRole("button", { name: "Favourite (swipe up)" }).click();
  await expect(page.getByRole("status")).toContainText(first);
  const { characters } = await taverne.api<{
    characters: ReadonlyArray<{ name: string; fav: boolean }>;
  }>("GET", "/characters");
  expect(characters.filter(({ fav }) => fav).map(({ name }) => name)).toEqual([first]);
});

test("the chat button opens the card's chat", async ({ page }) => {
  const name = await nameOf(page);
  await page.getByRole("button", { name: "Chat (swipe right)" }).click();
  await expect(page).toHaveURL(`/chat/${name}`);
  await expect(page.getByRole("button", { name: "Start a chat" })).toBeVisible();
});
