import type { Page } from "@playwright/test";
import { MODEL, promptText } from "../harness/provider.ts";
import { seedCharacter, seedChat } from "../harness/seed.ts";
import { KEY } from "../harness/taverne.ts";
import { expect, test } from "../harness/test.ts";

const messages = (page: Page) => page.getByRole("main").getByRole("article");

const send = async (page: Page, text: string) => {
  await page.getByRole("textbox", { name: "Message" }).fill(text);
  await page.getByRole("button", { name: "Send" }).click();
};

const paragraphs = (label: string, count: number) =>
  Array.from({ length: count }, (_, at) => `${label} ${at + 1} of the tale.\n\n`);

/** Notes on every frame how far the chat is scrolled and where message `at` stands. */
const recordScroll = (page: Page, at: number) =>
  page.evaluate((at) => {
    const message = document.querySelector(`[data-message="${at}"]`);
    const scroller = message?.closest(".overflow-y-auto");
    if (!message || !scroller) throw new Error(`message ${at} is not in the chat`);
    const frames: Array<{ top: number; left: number; stands: number }> = [];
    Object.assign(globalThis, { frames });
    const note = () => {
      frames.push({
        top: scroller.scrollTop,
        left: scroller.scrollHeight - scroller.clientHeight - scroller.scrollTop,
        stands: message.getBoundingClientRect().top,
      });
      requestAnimationFrame(note);
    };
    note();
  }, at);

const scrollFrames = (page: Page) =>
  page.evaluate(
    () =>
      (globalThis as unknown as { frames: Array<{ top: number; left: number; stands: number }> })
        .frames,
  );

test("a character made in the editor answers in a new chat, token by token", async ({
  page,
  provider,
}) => {
  await page.goto("/characters/new");
  await page.getByRole("textbox", { name: "Name", exact: true }).fill("Mira");
  await page.getByRole("textbox", { name: /^Description/ }).fill("Mira keeps the inn.");
  await page.getByRole("textbox", { name: "First message" }).fill("Welcome in, {{user}}.");
  const created = page.waitForResponse((answer) => answer.status() === 201);
  await page.getByRole("button", { name: "Create character" }).click();
  await created;
  await page.goto("/chat/Mira");
  await page.getByRole("button", { name: "Start a chat" }).click();
  await expect(page).toHaveURL(/\?chat=/);
  await expect(messages(page)).toHaveText([/Welcome in, User\./]);

  const held = provider.hold();
  await send(page, "Any room left?");
  const writer = await held;
  writer.text("One room, ");
  await expect(messages(page).last()).toContainText("One room,");
  await expect(page.getByRole("button", { name: "Stop" })).toBeVisible();
  writer.text("under the roof.");
  await expect(messages(page).last()).toContainText("One room, under the roof.");
  writer.finish();
  await expect(page.getByRole("button", { name: "Stop" })).toBeHidden();
  await expect(messages(page)).toHaveText([/Welcome in/, /Any room left\?/, /One room, under/]);
  await expect(
    messages(page)
      .last()
      .getByTitle(/^120 prompt .* 30 completion/),
  ).toBeVisible();

  expect(provider.asked).toHaveLength(1);
  const [asked] = provider.asked;
  expect(asked?.authorization).toBe(`Bearer ${KEY}`);
  expect(asked?.body).toMatchObject({ model: MODEL, stream: true });
  expect(asked?.body.messages).toContainEqual({ role: "system", content: "Mira keeps the inn." });
  expect(asked?.body.messages.at(-1)).toEqual({ role: "user", content: "Any room left?" });
});

test.fail(
  "what is typed before the first chat starts is still there once it has",
  {
    annotation: { type: "bug", description: "the new chat's URL remounts the page and its draft" },
  },
  async ({ page, taverne }) => {
    await page.goto(`/chat/${await seedCharacter(taverne, "Mira")}`);
    const box = page.getByRole("textbox", { name: "Message" });
    await box.fill("Any room left?");
    await page.getByRole("button", { name: "Start a chat" }).click();
    await expect(page).toHaveURL(/\?chat=/);
    await expect(messages(page)).toHaveCount(1);
    await expect(box).toHaveValue("Any room left?", { timeout: 3_000 });
  },
);

test("a reader above the end stays there while a reply streams and when it ends", async ({
  page,
  provider,
  taverne,
}) => {
  await page.goto(await seedChat(taverne, "Mira", { first_mes: paragraphs("Line", 60).join("") }));
  const held = provider.hold();
  await send(page, "Go on.");
  const writer = await held;
  for (const piece of paragraphs("Opening", 5)) writer.text(piece);
  await expect(messages(page).last()).toContainText("Opening 5");

  await messages(page).last().hover();
  await page.mouse.wheel(0, -900);
  await recordScroll(page, 0);
  await expect
    .poll(async () => {
      const [last, before] = (await scrollFrames(page)).reverse();
      return last !== undefined && last.left > 500 && last.top === before?.top;
    }, "the reader came to rest above the end")
    .toBe(true);
  const rested = (await scrollFrames(page)).length;

  for (const piece of paragraphs("Later", 15)) writer.text(piece);
  await expect(messages(page).last()).toContainText("Later 15");
  writer.finish();
  await expect(page.getByRole("button", { name: "Stop" })).toBeHidden();
  await expect(messages(page).last().getByText("1 / 1")).toBeAttached();

  const stands = (await scrollFrames(page)).slice(rested).map((frame) => frame.stands);
  expect(Math.max(...stands) - Math.min(...stands)).toBeLessThanOrEqual(1);
});

test("a reader at the end follows the reply down and never jumps back", async ({
  page,
  provider,
  taverne,
}) => {
  await page.goto(await seedChat(taverne, "Mira", { first_mes: paragraphs("Line", 60).join("") }));
  const held = provider.hold();
  await send(page, "Go on.");
  const writer = await held;
  writer.text("It began so. ");
  await expect(messages(page).last()).toContainText("It began so.");
  await recordScroll(page, 0);
  for (const piece of paragraphs("Later", 15)) writer.text(piece);
  await expect(messages(page).last()).toContainText("Later 15");
  writer.finish();
  await expect(page.getByRole("button", { name: "Stop" })).toBeHidden();
  await expect
    .poll(async () => (await scrollFrames(page)).at(-1)?.left, "pixels below the reader")
    .toBeLessThanOrEqual(1);

  const tops = (await scrollFrames(page)).map((frame) => frame.top);
  const back = tops.slice(1).map((top, at) => (tops[at] ?? 0) - top);
  expect(Math.max(...back), "pixels jumped back in one frame").toBeLessThanOrEqual(1);
});

test("an edited message is kept and is what the model reads next", async ({
  page,
  provider,
  taverne,
}) => {
  await page.goto(await seedChat(taverne, "Mira"));
  provider.reply("A fine evening.");
  await send(page, "Good morning.");
  await expect(messages(page).last()).toContainText("A fine evening.");

  await messages(page).nth(1).hover();
  await messages(page).nth(1).getByRole("button", { name: "Edit" }).click();
  await page.getByRole("textbox", { name: "Message text" }).fill("Good evening, keeper.");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(messages(page).nth(1)).toContainText("Good evening, keeper.");
  await page.reload();
  await expect(messages(page).nth(1)).toContainText("Good evening, keeper.");

  provider.reply("The stew is hot.");
  await send(page, "What is for supper?");
  await expect(messages(page).last()).toContainText("The stew is hot.");
  const prompt = provider.asked.map(promptText)[1];
  expect(prompt).toContain("Good evening, keeper.");
  expect(prompt).not.toContain("Good morning.");
});

test("a new swipe and a regenerated reply stand beside and in place of the last", async ({
  page,
  provider,
  taverne,
}) => {
  await page.goto(await seedChat(taverne, "Mira"));
  provider.reply("First answer.");
  await send(page, "Tell me.");
  const last = messages(page).last();
  await expect(last).toContainText("First answer.");

  provider.reply("Second answer.");
  await last.getByRole("button", { name: "New swipe" }).click();
  await expect(last).toContainText("Second answer.");
  await expect(last).toContainText("2 / 2");
  await last.getByRole("button", { name: "Previous swipe" }).click();
  await expect(last).toContainText("First answer.");
  await expect(last).toContainText("1 / 2");

  provider.reply("Third answer.");
  await last.hover();
  await last.getByRole("button", { name: "Regenerate" }).click();
  await expect(last).toContainText("Third answer.");
  await expect(messages(page)).toHaveCount(3);
  expect(provider.asked).toHaveLength(3);
  expect(provider.asked.map(({ body }) => body.messages.at(-1)?.content)).toEqual([
    "Tell me.",
    "Tell me.",
    "Tell me.",
  ]);
});

test("a branch holds the chat up to its message and leaves the chat it came from whole", async ({
  page,
  provider,
  taverne,
}) => {
  const original = await seedChat(taverne, "Mira");
  await page.goto(original);
  provider.reply("North or south?");
  await send(page, "Where to?");
  await expect(messages(page)).toHaveCount(3);
  await expect(messages(page).last()).toContainText("North or south?");

  await messages(page).nth(1).hover();
  await messages(page).nth(1).getByRole("button", { name: "More actions" }).click();
  await page.getByRole("menuitem", { name: "Branch from here" }).click();
  await expect(
    page.getByRole("button", { name: /^Back to/ }).or(page.getByRole("link", { name: /^Back to/ })),
  ).toBeVisible();
  await expect(messages(page)).toHaveCount(2);
  provider.reply("The road is closed.");
  await send(page, "South, then.");
  await expect(messages(page).last()).toContainText("The road is closed.");
  expect(provider.asked.map(promptText)[1]).not.toContain("North or south?");

  await page.goto(original);
  await expect(messages(page)).toHaveCount(3);
  await expect(messages(page).last()).toContainText("North or south?");
});
