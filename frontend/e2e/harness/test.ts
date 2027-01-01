import { test as base, expect, type Page } from "@playwright/test";
import { type Provider, startProvider } from "./provider.ts";
import { startTaverne, type Taverne } from "./taverne.ts";

/**
 * Collects what a page does that no page may do: an uncaught error, an error
 * on the console, or a request that leaves this machine. `playwright.config.ts`
 * refuses the last; `page.route` would too, but it turns the HTTP cache off.
 */
const watch = (page: Page, origin: string, faults: Array<string>) => {
  const add = (fault: string) => faults.push(`${page.url()} ${fault}`.replaceAll(origin, ""));
  page.on("pageerror", (error) => add(`threw ${error.stack ?? error}`));
  page.on("console", (message) => {
    if (message.type() === "error") add(`logged ${message.text()} (${message.location().url})`);
  });
  page.on("request", (request) => {
    const url = new URL(request.url());
    if (/^https?:$/.test(url.protocol) && url.origin !== origin) add(`requested ${url}`);
  });
};

/**
 * A test with its own fake provider and its own taverne on an empty data
 * folder. It fails on any fault of its page, wherever in the test it happens.
 */
export const test = base.extend<{
  provider: Provider;
  taverne: Taverne;
  /** What went wrong on the page so far; a test that expects a fault takes it out. */
  faults: Array<string>;
}>({
  // biome-ignore lint/correctness/noEmptyPattern: Playwright reads the fixtures a fixture needs from this pattern.
  provider: async ({}, use) => {
    const provider = await startProvider();
    await use(provider);
    await provider.stop();
  },
  taverne: async ({ provider }, use) => {
    const taverne = await startTaverne(provider.url);
    await use(taverne);
    await taverne.stop();
  },
  baseURL: ({ taverne }, use) => use(taverne.url),
  // biome-ignore lint/correctness/noEmptyPattern: Playwright reads the fixtures a fixture needs from this pattern.
  faults: ({}, use) => use([]),
  page: async ({ page, taverne, faults }, use) => {
    watch(page, taverne.url, faults);
    await use(page);
    expect(faults, "faults of the page").toEqual([]);
  },
});

export { expect };
