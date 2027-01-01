import { readFile } from "node:fs/promises";
import { MODEL } from "../harness/provider.ts";
import { seedCharacter, seedChat } from "../harness/seed.ts";
import { expect, test } from "../harness/test.ts";

test("the picked preset's saved sampling is what the next reply is asked with", async ({
  page,
  provider,
  taverne,
}) => {
  const preset = await taverne.api<object>("GET", "/presets/chat-completion/Default");
  await taverne.api("PUT", "/presets/chat-completion/Calm", { ...preset, temperature: 0.4 });
  await page.goto("/settings?section=generation");
  await page.getByRole("combobox", { name: "Preset" }).selectOption("Calm");
  await expect(page.getByRole("slider", { name: /^Temperature 0\.4/ })).toBeVisible();
  await page.getByRole("slider", { name: /^Top P/ }).fill("0.5");
  await page.getByRole("button", { name: "Save preset" }).click();
  await expect(page.getByRole("button", { name: "Save preset" })).toBeDisabled();

  await page.goto(await seedChat(taverne, "Mira"));
  provider.reply("Softly now.");
  await page.getByRole("textbox", { name: "Message" }).fill("Hush.");
  await page.getByRole("button", { name: "Send" }).click();
  await expect(page.getByText("Softly now.")).toBeVisible();
  expect(provider.asked[0]?.body).toMatchObject({ temperature: 0.4, top_p: 0.5 });
});

test("a connection saved as a profile comes back when it is applied", async ({ page, taverne }) => {
  await page.goto("/settings?section=profiles");
  await page.getByRole("textbox", { name: "New profile name" }).fill("Evening");
  await page.getByRole("button", { name: "Save as profile" }).click();
  await expect(page.getByText("Evening keeps the connection in use now.")).toBeVisible();

  await taverne.api("PUT", "/connection", { provider: "custom", model: "another/model" });
  await page.getByRole("button", { name: "Apply" }).click();
  await expect
    .poll(async () => (await taverne.api<{ model: string }>("GET", "/connection")).model)
    .toBe(MODEL);
  await page.goto("/settings?section=connection");
  await expect(page.getByText(`Replies come from ${MODEL}.`)).toBeVisible();
});

test("the workspace backup holds the cards and not the keys", async ({ page, taverne }) => {
  await seedCharacter(taverne, "Mira");
  await page.goto("/settings?section=backup");
  const downloading = page.waitForEvent("download");
  await page.getByRole("link", { name: "Export Workspace (.zip)" }).click();
  const download = await downloading;
  expect(download.suggestedFilename()).toMatch(/\.zip$/);
  const archive = (await readFile(await download.path())).toString("latin1");
  expect(archive.slice(0, 2)).toBe("PK");
  expect(archive).toContain("characters/Mira.png");
  expect(archive).toContain("settings.json");
  expect(archive).not.toContain("secrets.json");
});
