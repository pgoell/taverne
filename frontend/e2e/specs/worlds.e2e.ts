import { promptText } from "../harness/provider.ts";
import { seedChat } from "../harness/seed.ts";
import { expect, test } from "../harness/test.ts";

const LORE = "Eldoria is a city drowned beneath the lake.";

test("a lorebook entry goes into the prompt once its key comes up in the chat it is bound to", async ({
  page,
  provider,
  taverne,
}) => {
  await page.goto("/worlds");
  await page.getByRole("textbox", { name: "New lorebook name" }).fill("Realm");
  await page.getByRole("button", { name: "Create lorebook" }).click();
  await expect(page.getByRole("heading", { name: "Realm" })).toBeVisible();
  await page.getByRole("button", { name: "Add entry" }).click();
  await page.getByRole("textbox", { name: "Title" }).fill("The drowned city");
  await page.getByRole("textbox", { name: "Keys", exact: true }).fill("Eldoria");
  await page.getByRole("textbox", { name: "Content" }).fill(LORE);
  await page.getByRole("button", { name: "Save lorebook" }).click();
  await expect(page.getByRole("button", { name: "Save lorebook" })).toBeDisabled();

  await page.goto(await seedChat(taverne, "Mira"));
  const message = page.getByRole("textbox", { name: "Message" });
  const last = page.getByRole("main").getByRole("article").last();
  await page.getByRole("combobox", { name: "Chat lorebook" }).selectOption("Realm");
  await expect(page.getByRole("link", { name: "Open", exact: true })).toBeVisible();

  provider.reply("And to you.");
  await message.fill("Good evening.");
  await page.getByRole("button", { name: "Send" }).click();
  await expect(last).toContainText("And to you.");

  provider.reply("Few speak of it.");
  await message.fill("What became of Eldoria?");
  await page.getByRole("button", { name: "Send" }).click();
  await expect(last).toContainText("Few speak of it.");
  expect(provider.asked.map((asked) => promptText(asked).includes(LORE))).toEqual([false, true]);

  await page.getByRole("button", { name: "Prompt" }).click();
  const inspector = page.getByRole("complementary", { name: "Prompt" });
  await inspector.getByText("Activated lorebook entries (1)").click();
  await expect(inspector.getByText("Realm - The drowned city")).toBeVisible();
});

test.fail(
  "deleting a lorebook asks for it no more",
  {
    annotation: { type: "bug", description: "the deleted lorebook is read again and logs a 404" },
  },
  async ({ page, taverne }) => {
    await taverne.api("PUT", "/worlds/Realm", { entries: {} });
    await page.goto("/worlds?name=Realm");
    await page.getByRole("button", { name: "Delete lorebook" }).click();
    await page.getByRole("button", { name: "Delete lorebook" }).click();
    await expect(page.getByText("No lorebooks yet.")).toBeVisible();
    await expect(page).toHaveURL("/worlds", { timeout: 3_000 });
  },
);

test.fail(
  "deleting a lorebook with unsaved edits closes it",
  {
    annotation: { type: "bug", description: "the Unsaved guard still blocks the Router" },
  },
  async ({ page, taverne }) => {
    await taverne.api("PUT", "/worlds/Realm", { entries: {} });
    await page.goto("/worlds?name=Realm");
    await page.getByRole("button", { name: "Add entry" }).click();
    await page.getByRole("button", { name: "Delete lorebook" }).click();
    await page.getByRole("button", { name: "Delete lorebook" }).click();
    await expect(page.getByText("No lorebooks yet.")).toBeVisible();
    await expect(page).toHaveURL("/worlds", { timeout: 3_000 });
  },
);
