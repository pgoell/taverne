import { Schema } from "effect";
import type { Tone } from "../../../components/ui/Toasts.ts";

/** An `effect` event as the run's stream carries it. */
export interface Effect {
  readonly command: string;
  readonly data: { readonly [key: string]: unknown };
  readonly answer?: number | null | undefined;
}

/** What `/input`, `/popup` and `/buttons` ask the user. */
export const Asked = Schema.Struct({
  /** The effect's ticket, which the answer is sent under. */
  ticket: Schema.Number,
  /** Which of the three commands asked, which is how the dialog is drawn. */
  shape: Schema.Literals(["input", "popup", "buttons"]),
  /** The text the command was given, which is the question. */
  question: Schema.String,
  /** What `/input` starts with. */
  value: Schema.String,
  rows: Schema.Number,
  ok: Schema.String,
  /** The label of the button that cancels, or `null` when none does. */
  cancel: Schema.NullOr(Schema.String),
  /** What `/buttons` shows, one button each. */
  labels: Schema.Array(Schema.String),
  /** Whether `/buttons` takes several labels at once rather than one press. */
  multiple: Schema.Boolean,
  /**
   * Whether `/popup` was asked for the button that was pressed rather than
   * its own text.
   */
  result: Schema.Boolean,
  large: Schema.Boolean,
});
export type Asked = typeof Asked.Type;

/**
 * What the client does with one effect.
 *
 * A command taverne's UI has no counterpart for is `ignore`: the run goes on,
 * and one that waits is answered with nothing rather than left hanging.
 */
export type Plan =
  | { readonly kind: "toast"; readonly title: string; readonly text: string; readonly tone: Tone }
  | { readonly kind: "ask"; readonly asked: Asked }
  | { readonly kind: "answer"; readonly value: string }
  | { readonly kind: "handle" }
  | { readonly kind: "copy"; readonly text: string }
  | { readonly kind: "paste" }
  | { readonly kind: "compose"; readonly text: string }
  | { readonly kind: "ignore"; readonly command: string };

const text = (data: Effect["data"], key: string) => {
  const { named } = data;
  const found =
    typeof named === "object" && named !== null
      ? (named as { readonly [key: string]: unknown })[key]
      : undefined;
  return typeof found === "string" ? found : undefined;
};

const unnamed = (data: Effect["data"]) => {
  const found = data.unnamed;
  return typeof found === "string" ? found : "";
};

const on = (value: string | undefined) =>
  value !== undefined && ["true", "on", "1"].includes(value.trim().toLowerCase());

const tones: ReadonlyArray<Tone> = ["info", "success", "warning", "error"];

const toneOf = (data: Effect["data"]): Tone => {
  const given = text(data, "severity");
  return tones.find((tone) => tone === given) ?? "info";
};

/** The labels `/buttons` was given: a JSON list, else one label. */
const labelsOf = (data: Effect["data"]): ReadonlyArray<string> => {
  const given = text(data, "labels") ?? "";
  if (given.trimStart().startsWith("[")) {
    try {
      const read: unknown = JSON.parse(given);
      if (Array.isArray(read)) return read.map((one) => String(one));
    } catch {
      return [given];
    }
  }
  return given === "" ? [] : [given];
};

/** SillyTavern's `/input` opens four rows unless the call says otherwise. */
const ROWS = 4;

const rowsOf = (data: Effect["data"]) => {
  const given = Number(text(data, "rows") ?? "");
  if (Number.isFinite(given) && given >= 1) return Math.min(12, Math.trunc(given));
  return ROWS;
};

const asking = (effect: Effect, shape: Asked["shape"], ticket: number): Plan => ({
  kind: "ask",
  asked: {
    ticket,
    shape,
    question: unnamed(effect.data),
    value: text(effect.data, "default") ?? "",
    rows: rowsOf(effect.data),
    ok: text(effect.data, "okButton") ?? "OK",
    cancel: shape === "buttons" ? null : (text(effect.data, "cancelButton") ?? "Cancel"),
    labels: labelsOf(effect.data),
    multiple: on(text(effect.data, "multiple")),
    result: on(text(effect.data, "result")),
    large: on(text(effect.data, "large")) || on(text(effect.data, "wide")),
  },
});

/**
 * What the client does with `effect`, told whether this is a phone.
 *
 * `/echo` becomes a toast, the three commands that ask the user become a
 * dialog, and the rest either reach something the frontend owns or are
 * ignored.
 */
export const planOf = (effect: Effect, mobile: boolean): Plan => {
  const ticket = effect.answer ?? null;
  switch (effect.command) {
    case "echo":
      return {
        kind: "toast",
        title: text(effect.data, "title") ?? "",
        text: unnamed(effect.data),
        tone: toneOf(effect.data),
      };
    case "input":
    case "popup":
    case "buttons":
      return ticket === null
        ? { kind: "ignore", command: effect.command }
        : asking(effect, effect.command, ticket);
    case "clipboard-set":
      return { kind: "copy", text: unnamed(effect.data) };
    case "clipboard-get":
      return { kind: "paste" };
    case "is-mobile":
      return { kind: "answer", value: mobile ? "true" : "false" };
    case "loader-show":
      return { kind: "handle" };
    case "loader-hide":
    case "loader-stop":
      return { kind: "answer", value: "true" };
    case "setinput":
      return { kind: "compose", text: unnamed(effect.data) };
    default:
      return { kind: "ignore", command: effect.command };
  }
};

/** What an `error` event says, besides whether `/abort` silenced it. */
export interface Stopped {
  readonly message: string;
  readonly command?: string | null | undefined;
  readonly line?: number | null | undefined;
  readonly column?: number | null | undefined;
}

/** Where a run stopped, as the error names it, counted from 1. */
const placeOf = (stopped: Stopped): string => {
  if (stopped.line === null || stopped.line === undefined) return "";
  return stopped.column === null || stopped.column === undefined
    ? ` (line ${stopped.line})`
    : ` (line ${stopped.line}, column ${stopped.column})`;
};

/** Why a run stopped, in one line: the command that refused, what it said, and where. */
export const reasonOf = (stopped: Stopped): string =>
  `${stopped.command ? `${stopped.command}: ` : ""}${stopped.message}${placeOf(stopped)}`;

/** How a dialog was closed: a press of a button, or a dismissal. */
export const Closed = Schema.Struct({
  how: Schema.Literals(["ok", "cancel", "dismissed", "pressed"]),
  /** The label that was pressed, for `pressed`, and empty otherwise. */
  label: Schema.String,
});
export type Closed = typeof Closed.Type;

/**
 * What the run is told once the dialog closes, which is what the command
 * leaves in the pipe.
 *
 * SillyTavern's own answers: `/input` leaves what was typed, and nothing at
 * all when it was cancelled; `/popup` leaves its own text, or `1`, `0` and
 * nothing for the three ways it can close when the call asked for
 * `result=true`; and `/buttons` leaves the label that was pressed, or the
 * JSON list of the labels that were on under `multiple=true`
 * (<https://docs.sillytavern.app/usage/st-script/>).
 */
export const answerOf = (
  asked: Asked,
  closed: Closed,
  typed: string,
  toggled: ReadonlyArray<string>,
): string => {
  if (asked.shape === "input") return closed.how === "ok" ? typed : "";
  if (asked.shape === "buttons") {
    if (asked.multiple) return JSON.stringify(closed.how === "ok" ? toggled : []);
    return closed.how === "pressed" ? closed.label : "";
  }
  if (!asked.result) return asked.question;
  return closed.how === "ok" ? "1" : closed.how === "cancel" ? "0" : "";
};
