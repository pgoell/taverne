import { describe, expect, it } from "vitest";
import { isScript, type Listed, type Offer, offerOf, taken } from "./Completion.ts";

const named = (name: string, values: ReadonlyArray<string> = []) => ({
  name,
  kind: "text",
  required: false,
  values,
});

/** A few rows as `GET /api/script/commands` serves them. */
const commands: ReadonlyArray<Listed> = [
  {
    name: "echo",
    command: "echo",
    takes_text: true,
    named: [named("severity", ["info", "warning"])],
  },
  { name: "pass", command: "pass", takes_text: true, named: [] },
  { name: "prompt", command: "input", takes_text: true, named: [named("default")] },
  { name: "send", command: "send", takes_text: true, named: [named("at"), named("name")] },
  { name: "sendas", command: "sendas", takes_text: true, named: [named("at"), named("name")] },
];

const offered = (draft: string) => offerOf(draft, draft.length, commands);

const offer = (draft: string): Offer => {
  const found = offered(draft);
  if (found === null) throw new Error(`nothing offered for ${draft}`);
  return found;
};

const labels = (draft: string) => offer(draft).options.map((one) => one.label);

/** The draft after taking the option at `index` of what is offered for it. */
const take = (draft: string, index: number) => {
  const found = offer(draft);
  const option = found.options[index];
  if (option === undefined) throw new Error(`no option ${index} for ${draft}`);
  return taken(draft, found, option);
};

describe("the command input", () => {
  it("runs a draft that starts with a command as a script", () => {
    expect(isScript("/echo hi")).toBe(true);
    expect(isScript("  /echo hi")).toBe(true);
    expect(isScript("hello /echo")).toBe(false);
    expect(isScript("")).toBe(false);
  });

  it("completes /sen to /send", () => {
    expect(labels("/sen")).toEqual(["/send", "/sendas"]);
    expect(take("/sen", 0)).toBe("/send ");
  });

  it("offers name= for /sendas", () => {
    expect(labels("/sendas ")).toEqual(["at=", "name="]);
    expect(take("/sendas ", 1)).toBe("/sendas name=");
  });

  it("leaves out an argument the call already writes", () => {
    expect(labels("/sendas at=2 ")).toEqual(["name="]);
  });

  it("names the command an alias calls", () => {
    expect(offer("/prom").options).toEqual([
      { label: "/prompt", hint: "/input", insert: "/prompt " },
    ]);
  });

  it("offers the values an argument takes once it carries its =", () => {
    expect(offer("/echo severity=w").options.map((one) => one.insert)).toEqual([
      "severity=warning",
    ]);
    expect(take("/echo severity=w", 0)).toBe("/echo severity=warning");
  });

  it("completes the command after a pipe, not the one before it", () => {
    expect(labels("/echo one | /sen")).toEqual(["/send", "/sendas"]);
    expect(take("/echo one | /sen", 0)).toBe("/echo one | /send ");
  });

  it("offers nothing for a draft that is no script, or a name nothing starts with", () => {
    expect(offered("hello")).toBe(null);
    expect(offered("/zzz")).toBe(null);
  });
});
