import { describe, expect, it } from "vitest";
import { type Asked, answerOf, type Effect, planOf } from "./effects.ts";

const effect = (
  command: string,
  named: { readonly [key: string]: string } = {},
  unnamed = "",
  answer?: number,
): Effect => ({
  command,
  data: { named, unnamed },
  ...(answer === undefined ? {} : { answer }),
});

describe("what the client does with an effect", () => {
  it("shows /echo as a toast of the severity it was given", () => {
    expect(
      planOf(effect("echo", { severity: "warning", title: "Tea" }, "out of tea"), false),
    ).toEqual({ kind: "toast", title: "Tea", text: "out of tea", tone: "warning" });
    expect(planOf(effect("echo", { severity: "nonsense" }, "hi"), false)).toMatchObject({
      tone: "info",
    });
  });

  it("asks the user for /input, with the default it was given", () => {
    const plan = planOf(
      effect("input", { default: "tea", rows: "3" }, "What shall I pour?", 1),
      false,
    );

    expect(plan).toEqual({
      kind: "ask",
      asked: {
        ticket: 1,
        shape: "input",
        question: "What shall I pour?",
        value: "tea",
        rows: 3,
        ok: "OK",
        cancel: "Cancel",
        labels: [],
        multiple: false,
        result: false,
        large: false,
      },
    });
  });

  it("reads the labels /buttons was given as a JSON list", () => {
    const plan = planOf(effect("buttons", { labels: '["tea","coffee"]' }, "Which?", 7), false);

    expect(plan).toMatchObject({ kind: "ask", asked: { labels: ["tea", "coffee"], cancel: null } });
  });

  it("answers /is-mobile from the device", () => {
    expect(planOf(effect("is-mobile", {}, "", 2), true)).toEqual({ kind: "answer", value: "true" });
    expect(planOf(effect("is-mobile", {}, "", 2), false)).toEqual({
      kind: "answer",
      value: "false",
    });
  });

  it("ignores a command the UI has no counterpart for", () => {
    expect(planOf(effect("bgcol"), false)).toEqual({ kind: "ignore", command: "bgcol" });
    expect(planOf(effect("pick-icon", {}, "", 3), false)).toEqual({
      kind: "ignore",
      command: "pick-icon",
    });
  });

  it("leaves in the pipe what the dialog was closed with", () => {
    const asked: Asked = {
      ticket: 1,
      shape: "input",
      question: "Which?",
      value: "",
      rows: 4,
      ok: "OK",
      cancel: "Cancel",
      labels: ["tea", "coffee"],
      multiple: false,
      result: false,
      large: false,
    };

    expect(answerOf(asked, { how: "ok", label: "" }, "tea", [])).toBe("tea");
    expect(answerOf(asked, { how: "dismissed", label: "" }, "tea", [])).toBe("");
    const popup = { ...asked, shape: "popup" } as const;
    expect(answerOf(popup, { how: "ok", label: "" }, "", [])).toBe("Which?");
    expect(answerOf({ ...popup, result: true }, { how: "ok", label: "" }, "", [])).toBe("1");
    expect(answerOf({ ...popup, result: true }, { how: "cancel", label: "" }, "", [])).toBe("0");
    expect(answerOf({ ...popup, result: true }, { how: "dismissed", label: "" }, "", [])).toBe("");
    const buttons = { ...asked, shape: "buttons" } as const;
    expect(answerOf(buttons, { how: "pressed", label: "coffee" }, "", [])).toBe("coffee");
    expect(answerOf(buttons, { how: "dismissed", label: "" }, "", [])).toBe("");
    expect(answerOf({ ...buttons, multiple: true }, { how: "ok", label: "" }, "", ["tea"])).toBe(
      '["tea"]',
    );
    expect(
      answerOf({ ...buttons, multiple: true }, { how: "dismissed", label: "" }, "", ["tea"]),
    ).toBe("[]");
  });

  it("writes /setinput into the composer and /clipboard-set to the clipboard", () => {
    expect(planOf(effect("setinput", {}, "/echo again"), false)).toEqual({
      kind: "compose",
      text: "/echo again",
    });
    expect(planOf(effect("clipboard-set", {}, "copied"), false)).toEqual({
      kind: "copy",
      text: "copied",
    });
  });
});
