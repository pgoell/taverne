import type { Locator, Page, Request } from "@playwright/test";
import { type AppRoute, SettingsSection } from "../../src/routes.ts";
import { seedCharacter, seedChat } from "../harness/seed.ts";
import type { Taverne } from "../harness/taverne.ts";
import { expect, test } from "../harness/test.ts";

const LONG_NAME = "Archmagistrate_Thelonius_Vanderbilt_the_Unyielding";
const WIDE_GREETING = [
  "Look: https://example.com/a/path/that/never/breaks/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
  "| a | b | c | d |\n|---|---|---|---|\n| long cell content | long cell content | long cell content | x |",
  "```\na code block line that is very long and does not wrap because it is preformatted\n```",
].join("\n\n");

const IMAGE_MODELS =
  "/settings?section=images logged Failed to load resource: the server responded with a status of 400 (Bad Request) (/api/images/models)";

/**
 * The faults taverne has today, asserted to the letter: a new one fails the
 * sweep, and so does a fixed one until its line goes from here.
 */
const KNOWN: Record<string, Record<string, ReadonlyArray<string>>> = {
  "desktop pages": {
    Home: [`h1 "${LONG_NAME.slice(0, 40)}" runs out of its box`],
    Discover: [`h2 "${LONG_NAME.slice(0, 40)}" runs out of its box`],
    Chat: [`h2 "${LONG_NAME.slice(0, 40)}" runs out of its box`],
    GroupChat: ['aside "Group" scrolls sideways'],
  },
  "desktop settings": { "Settings images": [IMAGE_MODELS] },
  "mobile pages": {
    Home: [`h1 "${LONG_NAME.slice(0, 40)}" runs out of its box`],
    Discover: [`h2 "${LONG_NAME.slice(0, 40)}" runs out of its box`],
    Search: ['div "In chats#-#-#@#h#m#s#ms - ##Lo" scrolls sideways'],
    NewGroup: [`div "Oren${LONG_NAME.slice(0, 36)}" scrolls sideways`],
    Assistant: [`div "What should change about ${LONG_NAME.slice(0, 15)}" scrolls sideways`],
    Worlds: ['h2 "Realm" is too narrow to read'],
  },
  "mobile settings": { "Settings images": [IMAGE_MODELS] },
};

interface Seeded {
  readonly chat: string;
  readonly group: string;
}

/** A folder with one of everything, under a name that does not break. */
const seed = async (taverne: Taverne): Promise<Seeded> => {
  const chat = await seedChat(taverne, LONG_NAME, {
    first_mes: WIDE_GREETING,
    tags: ["innkeeper", "slow burn"],
  });
  await seedCharacter(taverne, "Oren");
  const group = await taverne.api<{ id: string }>("POST", "/groups", {
    name: `Company_of_${LONG_NAME}`,
    members: [`${LONG_NAME}.png`, "Oren.png"],
  });
  await taverne.api("POST", `/groups/${group.id}/chats`, {});
  await taverne.api("PUT", "/worlds/Realm", {
    entries: { 0: { uid: 0, key: ["Eldoria"], comment: "Eldoria", content: "A drowned city." } },
  });
  await taverne.api("POST", "/profiles/capture", { name: `Profile_${LONG_NAME}` });
  return { chat, group: group.id };
};

interface Visit {
  readonly url: (seeded: Seeded) => string;
  /** What only this page shows once it has loaded. */
  readonly shown: (page: Page) => Locator;
}

const heading = (name: string | RegExp) => (page: Page) =>
  page.getByRole("heading", { name, exact: true }).first();
const composer = (page: Page) => page.getByRole("textbox", { name: "Message" });
const at = (url: string, name: string | RegExp): Visit => ({
  url: () => url,
  shown: heading(name),
});

const pages: Record<Exclude<AppRoute["_tag"], "Settings">, Visit> = {
  Home: at("/", "Characters"),
  Discover: at("/discover", "Discover"),
  Chat: { url: ({ chat }) => chat, shown: composer },
  GroupChat: { url: ({ group }) => `/group/${group}`, shown: composer },
  Search: at("/search?q=Look", "In chats"),
  NewCharacter: at("/characters/new", "New character"),
  Character: at(`/characters/${LONG_NAME}`, LONG_NAME),
  NewGroup: at("/groups/new", "New group"),
  Group: {
    url: ({ group }) => `/groups/${group}`,
    shown: heading(`Company_of_${LONG_NAME}`),
  },
  Assistant: at(`/assistant?card=${LONG_NAME}`, /^What should change about/),
  Worlds: at("/worlds?name=Realm", "Realm"),
  NotFound: at("/no/such/page", "Nothing here"),
};

const sections: Record<SettingsSection, string> = {
  connection: "Connection",
  generation: "Generation",
  prompts: "Prompts",
  worlds: "Lorebooks",
  profiles: "Profiles & keys",
  personas: "Personas",
  speech: "Speech",
  translate: "Translation",
  "quick-replies": "Quick Replies",
  media: "Display & media",
  caption: "Captioning",
  expressions: "Expressions",
  images: "Images",
  vectors: "Memory & Data Bank",
  backup: "Backup & portability",
};

/**
 * Waits until no request has been open for 300 ms, as one answer can lead a
 * page to ask for more. The event stream never ends, so it does not count.
 */
const settling = (page: Page) => {
  const open = new Set<Request>();
  let changed = Date.now();
  const note = (change: (request: Request) => void) => (request: Request) => {
    if (new URL(request.url()).pathname === "/api/events") return;
    change(request);
    changed = Date.now();
  };
  const closed = note((request) => open.delete(request));
  page.on(
    "request",
    note((request) => open.add(request)),
  );
  page.on("requestfinished", closed);
  page.on("requestfailed", closed);
  return () =>
    expect
      .poll(() => open.size === 0 && Date.now() - changed >= 300, {
        message: "the page stopped asking",
        intervals: [50],
      })
      .toBe(true);
};

/**
 * What does not fit the page: a column or a heading wider than its place, a
 * heading squeezed until nobody can read it, and a control cut off where no
 * sideways scrolling reaches it.
 */
const misfits = (page: Page) =>
  page.evaluate(() => {
    const all = (selector: string) =>
      [...document.querySelectorAll(selector)].filter((element) =>
        element.checkVisibility({ visibilityProperty: true }),
      );
    const named = (element: Element) =>
      `${element.tagName.toLowerCase()} "${element.getAttribute("aria-label") ?? element.textContent?.trim().slice(0, 40).replace(/\d+/g, "#")}"`;
    const wider = (element: Element) => element.scrollWidth > element.clientWidth + 1;
    const ellipsis = (element: Element) => getComputedStyle(element).textOverflow === "ellipsis";
    const clipper = (element: Element): Element | undefined => {
      const { left, right } = element.getBoundingClientRect();
      for (let box = element.parentElement; box !== null; box = box.parentElement) {
        if (getComputedStyle(box).overflowX === "visible") continue;
        const clip = box.getBoundingClientRect();
        if (left < clip.left - 1 || right > clip.right + 1) return box;
      }
      return undefined;
    };
    const lost = (element: Element) => {
      if (element.getBoundingClientRect().width <= 1) return false;
      const box = clipper(element);
      return box !== undefined && ["hidden", "clip"].includes(getComputedStyle(box).overflowX);
    };
    return [
      ...all("html, main, main header, .overflow-y-auto")
        .filter(wider)
        .map((element) => `${named(element)} scrolls sideways`),
      ...all("h1, h2, h3")
        .filter((element) => wider(element) && !ellipsis(element))
        .map((element) => `${named(element)} runs out of its box`),
      ...all("h1, h2, h3")
        .filter((element) => wider(element) && ellipsis(element) && element.clientWidth < 40)
        .map((element) => `${named(element)} is too narrow to read`),
      ...all("a, button, input, select, textarea")
        .filter(lost)
        .map((element) => `${named(element)} is cut off`),
    ];
  });

const settings = Object.fromEntries(
  SettingsSection.literals.map((section) => [
    `Settings ${section}`,
    at(`/settings?section=${section}`, sections[section]),
  ]),
);

for (const [name, visits] of Object.entries({ pages, settings })) {
  test(`every route of the ${name} loads clean and fits`, async ({
    page,
    taverne,
    faults,
  }, info) => {
    const seeded = await seed(taverne);
    const settled = settling(page);
    const found: Record<string, ReadonlyArray<string>> = {};
    for (const [route, { url, shown }] of Object.entries(visits)) {
      await test.step(route, async () => {
        await page.goto(url(seeded));
        await expect(shown(page)).toBeVisible();
        await settled();
        const wrong = [...(await misfits(page)), ...faults.splice(0)];
        if (wrong.length > 0) found[route] = wrong;
      });
    }
    expect(found).toEqual(KNOWN[`${info.project.name} ${name}`]);
  });
}
