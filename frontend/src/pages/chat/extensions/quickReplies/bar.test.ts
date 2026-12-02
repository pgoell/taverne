import { describe, expect, it } from "vitest";
import type { Script_Streamed } from "../../../../api/generated.ts";
import {
  freshReply,
  freshSet,
  type QuickReplySet,
} from "../../../../queries/extensions/quickReplies/Set.ts";
import { reasonOf } from "../../script/effects.ts";
import {
  failed,
  finished,
  inkOf,
  labelOf,
  openedChat,
  pressOf,
  RUNNING_TEXT,
  type Run,
  rowsOf,
  STARTED,
  shownOf,
  textOf,
  titleOf,
  wrote,
} from "./bar.ts";

const setWith = (
  name: string,
  replies: ReadonlyArray<Partial<typeof freshReply>>,
): QuickReplySet => ({
  ...freshSet(name),
  replies: replies.map((reply) => ({ ...freshReply, ...reply })),
});

const sets = new Map([
  ["Greetings", setWith("Greetings", [{ label: "Wave" }, { label: "Secret", isHidden: true }])],
  ["Moods", setWith("Moods", [{ label: "Smile" }])],
  ["Hidden", setWith("Hidden", [{ label: "Never", isHidden: true }])],
  ["Empty", freshSet("Empty")],
]);

describe("shownOf", () => {
  it("names the global sets, then the chat's, then the character's", () => {
    expect(
      shownOf({
        global: [{ set: "Greetings" }],
        chat: [{ set: "Moods" }],
        character: [{ set: "Hidden" }],
      }),
    ).toEqual(["Greetings", "Moods", "Hidden"]);
  });

  it("drops a set whose buttons are turned off", () => {
    expect(
      shownOf({
        global: [
          { set: "Greetings", is_visible: false },
          { set: "Moods", is_visible: true },
        ],
        chat: [],
        character: [],
      }),
    ).toEqual(["Moods"]);
  });

  it("shows a set whose list says nothing about its buttons", () => {
    expect(shownOf({ global: [{ set: "Greetings" }], chat: [], character: [] })).toEqual([
      "Greetings",
    ]);
  });

  it("names a set that two lists hold twice, as SillyTavern's bar does", () => {
    expect(
      shownOf({ global: [{ set: "Moods" }], chat: [{ set: "Moods" }], character: [] }),
    ).toEqual(["Moods", "Moods"]);
  });
});

describe("rowsOf", () => {
  it("keeps the order it is given and leaves out hidden replies", () => {
    const rows = rowsOf(["Moods", "Greetings"], sets);
    expect(rows.map((row) => row.set)).toEqual(["Moods", "Greetings"]);
    expect(rows[1]?.replies.map((reply) => reply.label)).toEqual(["Wave"]);
  });

  it("drops a set no file answers for", () => {
    expect(rowsOf(["Greetings", "Gone"], sets).map((row) => row.set)).toEqual(["Greetings"]);
  });

  it("drops a set with no replies and one whose replies are all hidden", () => {
    expect(rowsOf(["Empty", "Hidden"], sets)).toEqual([]);
  });

  it("carries the set's colour to its row", () => {
    const coloured = new Map([
      ["Moods", { ...setWith("Moods", [{ label: "Smile" }]), color: "red", onlyBorderColor: true }],
    ]);
    expect(rowsOf(["Moods"], coloured)[0]).toMatchObject({
      color: "red",
      onlyBorderColor: true,
    });
  });
});

const plain = { disableSend: false, injectInput: false, placeBeforeInput: false };

describe("pressOf", () => {
  it("sends plain text, replacing what the composer holds", () => {
    expect(pressOf(plain, "Hello there", "typed")).toEqual({
      kind: "compose",
      text: "Hello there ",
      send: true,
    });
  });

  it("runs text that starts with a slash as a script", () => {
    expect(pressOf(plain, "/echo hi", "")).toEqual({ kind: "script", script: "/echo hi " });
  });

  it("only fills the composer when the set sends nothing", () => {
    expect(pressOf({ ...plain, disableSend: true }, "Hello", "")).toEqual({
      kind: "compose",
      text: "Hello ",
      send: false,
    });
  });

  it("fills the composer with a script rather than running it when the set sends nothing", () => {
    expect(pressOf({ ...plain, disableSend: true }, "/echo hi", "")).toEqual({
      kind: "compose",
      text: "/echo hi ",
      send: false,
    });
  });

  it("puts the reply after what the composer holds when the set injects input", () => {
    expect(pressOf({ ...plain, injectInput: true }, "Hello", "typed")).toEqual({
      kind: "compose",
      text: "typed Hello",
      send: true,
    });
  });

  it("puts the reply before what the composer holds when the set places it first", () => {
    expect(
      pressOf({ ...plain, injectInput: true, placeBeforeInput: true }, "Hello", "typed"),
    ).toEqual({ kind: "compose", text: "Hello typed", send: true });
  });

  it("replaces an empty composer even when the set injects input", () => {
    expect(pressOf({ ...plain, injectInput: true }, "Hello", "")).toEqual({
      kind: "compose",
      text: "Hello ",
      send: true,
    });
  });

  it("runs a script that the composer's text is injected into", () => {
    expect(pressOf({ ...plain, injectInput: true, placeBeforeInput: true }, "/echo", "hi")).toEqual(
      { kind: "script", script: "/echo hi" },
    );
  });

  it("does not run a script that lands after the composer's text", () => {
    expect(pressOf({ ...plain, injectInput: true }, "/echo", "hi")).toEqual({
      kind: "compose",
      text: "hi /echo",
      send: true,
    });
  });
});

describe("inkOf", () => {
  it("reads dark text over a light button and light text over a dark one", () => {
    expect(inkOf("rgb(224, 189, 142)")).toBe("#101322");
    expect(inkOf("rgb(20, 24, 40)")).toBe("#f2f4f8");
    expect(inkOf("rgba(224, 189, 142, 0.9)")).toBe("#101322");
    expect(inkOf("#eee")).toBe("#101322");
    expect(inkOf("#101322")).toBe("#f2f4f8");
  });

  it("leaves the theme's own text for a colour it cannot measure", () => {
    expect(inkOf("transparent")).toBeUndefined();
    expect(inkOf("rebeccapurple")).toBeUndefined();
    expect(inkOf("")).toBeUndefined();
  });
});

describe("titleOf", () => {
  it("shows the title, falling back to the script the reply runs", () => {
    expect(titleOf({ ...freshReply, title: "Say hello", message: "/echo" })).toBe("Say hello");
    expect(titleOf({ ...freshReply, message: "/echo" })).toBe("/echo");
  });
});

describe("labelOf", () => {
  it("names a reply that carries no label after its set and place", () => {
    expect(labelOf({ ...freshReply, label: "Wave" }, "Greetings", 0)).toBe("Wave");
    expect(labelOf(freshReply, "Greetings", 2)).toBe("Greetings 3");
  });
});

const output = (text: string): Script_Streamed => ({ type: "output", text });
const done = (pipe: string): Script_Streamed => ({ type: "done", pipe });

describe("reasonOf", () => {
  it("names the command and the place a run stopped at", () => {
    expect(reasonOf({ message: "no such variable", command: "/mul", line: 2, column: 5 })).toBe(
      "/mul: no such variable (line 2, column 5)",
    );
  });

  it("reports a failure that names no command or place as it stands", () => {
    expect(reasonOf({ message: "the run stopped" })).toBe("the run stopped");
  });

  it("gives the line alone when the error names no column", () => {
    expect(reasonOf({ message: "bad", line: 3 })).toBe("bad (line 3)");
  });
});

/** A run's line after the events of a run, as the bar's own update applies them. */
const ran = (...events: ReadonlyArray<Script_Streamed>): Run =>
  events.reduce((run, event) => {
    switch (event.type) {
      case "output":
        return wrote(run, event.text);
      case "done":
        return finished(run, event.pipe);
      case "error":
        return event.quiet ? run : failed(run, reasonOf(event));
      default:
        return run;
    }
  }, STARTED);

describe("a run's events", () => {
  it("says it is running before anything has come back", () => {
    expect(textOf(STARTED)).toBe(RUNNING_TEXT);
  });

  it("keeps what the commands wrote, in the order they wrote it", () => {
    expect(textOf(ran(output("one"), output("two"), done("")))).toBe("one\ntwo");
  });

  it("shows the pipe of a run whose commands wrote nothing", () => {
    expect(textOf(ran(done("6")))).toBe("6");
  });

  it("leaves the pipe out when the commands wrote their own text", () => {
    expect(textOf(ran(output("hi"), done("hi")))).toBe("hi");
  });

  it("says nothing at all for a run that wrote nothing and left an empty pipe", () => {
    const run = ran(done(""));
    expect(textOf(run)).toBeUndefined();
    expect(run.running).toBe(false);
  });

  it("keeps what was written before a failure, and marks the run failed", () => {
    const run = ran(output("one"), { type: "error", message: "stopped", quiet: false });
    expect(textOf(run)).toBe("one\nstopped");
    expect(run.failed).toBe(true);
    expect(run.running).toBe(false);
  });

  it("stops saying it is running once the run is done", () => {
    expect(ran(output("one"), done("")).running).toBe(false);
  });
});

describe("openedChat", () => {
  it("names the chat to report and keys it by the card and the chat", () => {
    expect(openedChat({ card: "Ada", chat: "Ada - 2026" })).toEqual({
      card: "Ada",
      chat: "Ada - 2026",
      key: "Ada/Ada - 2026",
    });
  });

  it("keys two chats of one card apart, so each is reported on its own", () => {
    const first = openedChat({ card: "Ada", chat: "one" })?.key;
    expect(first).not.toBe(openedChat({ card: "Ada", chat: "two" })?.key);
    expect(first).not.toBe(openedChat({ card: "Bea", chat: "one" })?.key);
  });

  it("reports nothing for a group chat, which has no card, or before a chat is known", () => {
    expect(openedChat({ chat: "Crew - 2026" })).toBeUndefined();
    expect(openedChat({ card: "Ada" })).toBeUndefined();
    expect(openedChat({})).toBeUndefined();
  });
});
