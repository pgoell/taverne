import type { Page } from "@playwright/test";
import { seedCharacter } from "../harness/seed.ts";
import { expect, test } from "../harness/test.ts";

const conversationSaved = (page: Page) =>
  page.waitForResponse(
    (answer) =>
      answer.request().method() === "PUT" && answer.url().includes("/api/assistant/conversation"),
  );

const ask = async (page: Page, text: string) => {
  await page.getByRole("textbox", { name: "Ask the assistant" }).fill(text);
  await page.getByRole("button", { name: "Send" }).click();
};

test("a change the assistant proposes through a tool call is written once it is applied", async ({
  page,
  provider,
  taverne,
}) => {
  const card = await seedCharacter(taverne, "Mira");
  const description = async () =>
    (await taverne.api<{ card: { data: { description: string } } }>("GET", `/characters/${card}`))
      .card.data.description;
  provider.call("propose_character", {
    card,
    summary: "Gives Mira a cat.",
    fields: { description: "Mira keeps the inn and a grey cat." },
  });
  const held = provider.hold();

  await page.goto(`/assistant?card=${card}`);
  const questionSaved = conversationSaved(page);
  await ask(page, "Give her a pet.");
  await questionSaved;
  const writer = await held;
  const answerSaved = conversationSaved(page);
  writer.text("I gave her a cat.");
  writer.finish();
  await answerSaved;
  await expect(page.getByText("I gave her a cat.")).toBeVisible();
  await expect(page.getByText("Gives Mira a cat.")).toBeVisible();
  expect(provider.asked[1]?.body.messages.at(-1)).toMatchObject({ role: "tool" });
  expect(await description()).toBe("Mira keeps the inn.");

  await page.getByRole("button", { name: /^Apply/ }).click();
  await expect(page.getByText("Applied")).toBeVisible();
  expect(await description()).toBe("Mira keeps the inn and a grey cat.");
});

test.fail(
  "an answer that ends before its question is saved does not conflict with it",
  {
    annotation: {
      type: "bug",
      description: "a queued save keeps the revision from before the save ahead of it",
    },
  },
  async ({ page, provider }) => {
    provider.reply("Ask away.");
    await page.goto("/assistant");
    const answered = page.getByText("Ask away.");
    let held = false;
    await page.route("**/api/assistant/conversation*", async (route) => {
      if (route.request().method() === "PUT" && !held) {
        held = true;
        await answered.waitFor();
      }
      await route.continue();
    });
    const questionSaved = conversationSaved(page);
    await ask(page, "May I ask?");
    await questionSaved;
    const answerSaved = await conversationSaved(page);
    expect(answerSaved.status()).toBe(200);
  },
);
