import { UiSchema } from "@effect/ui";
import { Schema } from "effect";
import type { Quick_replies_Shown, Script_Streamed } from "../../../../api/generated.ts";
import type { QuickReplySet, Reply } from "../../../../queries/quickReplies/Set.ts";

export const QuickReplyBarMessage = UiSchema.TaggedEnum({
  PressedReply: { set: Schema.String, message: Schema.String },
  Wrote: { text: Schema.String },
  Finished: { pipe: Schema.String },
  Failed: { reason: Schema.String },
  DismissedRun: {},
});
export type QuickReplyBarMessage = typeof QuickReplyBarMessage.Type;

/** What a script run has said so far, shown in a line of its own above the buttons. */
export const Run = Schema.Struct({
  lines: Schema.Array(Schema.String),
  failed: Schema.Boolean,
  running: Schema.Boolean,
});
export type Run = typeof Run.Type;

export const STARTED: Run = { lines: [], failed: false, running: true };
export const RUNNING_TEXT = "Running...";

/** Where a run stopped, as the error names it, counted from 1. */
const placeOf = (line: number | null | undefined, column: number | null | undefined): string => {
  if (line === null || line === undefined) return "";
  return column === null || column === undefined
    ? ` (line ${line})`
    : ` (line ${line}, column ${column})`;
};

const reasonOf = (event: Extract<Script_Streamed, { type: "error" }>): string =>
  `${event.command ? `${event.command}: ` : ""}${event.message}${placeOf(event.line, event.column)}`;

/**
 * The message one event of a run turns into, or none for an event the bar
 * stays quiet about: an `effect`, which only a client can carry out and which
 * no command here asks for yet, and an error `/abort quiet=true` silenced.
 */
export const noticedOf = (event: Script_Streamed): QuickReplyBarMessage | undefined => {
  switch (event.type) {
    case "output":
      return QuickReplyBarMessage.Wrote({ text: event.text });
    case "done":
      return QuickReplyBarMessage.Finished({ pipe: event.pipe });
    case "error":
      return event.quiet ? undefined : QuickReplyBarMessage.Failed({ reason: reasonOf(event) });
    default:
      return undefined;
  }
};

export const wrote = (run: Run, text: string): Run => ({ ...run, lines: [...run.lines, text] });

/**
 * A finished run shows what its commands wrote, or, when they wrote nothing,
 * the value the last one left in the pipe, which is all a script such as
 * `/let x 2 | /mul {{var::x}} 3` has to show. A run that leaves neither shows
 * nothing rather than a bare "done".
 */
export const finished = (run: Run, pipe: string): Run => ({
  failed: false,
  running: false,
  lines: run.lines.length > 0 ? run.lines : pipe === "" ? [] : [pipe],
});

export const failed = (run: Run, reason: string): Run => ({
  lines: [...run.lines, reason],
  failed: true,
  running: false,
});

/** What the run's line reads, or none when there is nothing to say. */
export const textOf = (run: Run): string | undefined =>
  run.lines.length > 0 ? run.lines.join("\n") : run.running ? RUNNING_TEXT : undefined;

/** One set's buttons on the bar: the replies of it that are not hidden. */
export interface Row {
  readonly set: string;
  readonly color: string;
  readonly onlyBorderColor: boolean;
  readonly replies: ReadonlyArray<Reply>;
}

/**
 * The set lists in the order `ButtonUi.renderBar` reads them, every set it
 * leaves out dropped: the ones every chat shows, then the chat's, then the
 * character's
 * (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/ui/ButtonUi.js#L88>).
 *
 * A set in two of the three lists is named twice, as it is there.
 */
export const shownOf = (picked: {
  readonly global: ReadonlyArray<Quick_replies_Shown>;
  readonly chat: ReadonlyArray<Quick_replies_Shown>;
  readonly character: ReadonlyArray<Quick_replies_Shown>;
}): ReadonlyArray<string> =>
  [...picked.global, ...picked.chat, ...picked.character]
    .filter((shown) => shown.is_visible !== false)
    .map((shown) => shown.set);

/**
 * The rows the bar draws for those set names. A name no file answers for is
 * dropped, as is a set whose every reply is hidden, so the bar shows no empty
 * row while a set loads or after it is deleted.
 */
export const rowsOf = (
  names: ReadonlyArray<string>,
  sets: ReadonlyMap<string, QuickReplySet>,
): ReadonlyArray<Row> =>
  names.flatMap((name) => {
    const set = sets.get(name);
    if (set === undefined) return [];
    const replies = set.replies.filter((reply) => !reply.isHidden);
    return replies.length === 0
      ? []
      : [{ set: name, color: set.color, onlyBorderColor: set.onlyBorderColor, replies }];
  });

/** What pressing a quick reply does. */
export type Press =
  | { readonly kind: "script"; readonly script: string }
  | { readonly kind: "compose"; readonly text: string; readonly send: boolean };

/**
 * What a press does, as `QuickReplySet.executeWithOptions` decides it
 * (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/QuickReplySet.js#L138>).
 *
 * The reply's text takes in what the composer holds only when the set injects
 * input and the composer is not empty; otherwise it replaces it, with the
 * trailing space SillyTavern leaves. Text that then starts with `/` is a
 * script, unless the set only fills the composer, which stops a script from
 * running there too.
 */
export const pressOf = (
  set: Pick<QuickReplySet, "disableSend" | "injectInput" | "placeBeforeInput">,
  message: string,
  draft: string,
): Press => {
  const text =
    set.injectInput && draft.length > 0
      ? set.placeBeforeInput
        ? `${message} ${draft}`
        : `${draft} ${message}`
      : `${message} `;
  return text.startsWith("/") && !set.disableSend
    ? { kind: "script", script: text }
    : { kind: "compose", text, send: !set.disableSend };
};

const channelsOf = (color: string): ReadonlyArray<number> | undefined => {
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(color.trim());
  if (hex !== undefined && hex !== null) {
    const digits = hex[1] ?? "";
    const width = digits.length / 3;
    const parts = [0, 1, 2].map((at) => digits.slice(at * width, at * width + width));
    return parts.map((part) => Number.parseInt(width === 1 ? part + part : part, 16));
  }
  const rgb = /^rgba?\(([^)]+)\)$/i.exec(color.trim());
  if (rgb === null) return undefined;
  const parts = (rgb[1] ?? "")
    .split(/[,/\s]+/)
    .filter((part) => part !== "")
    .slice(0, 3)
    .map(Number);
  return parts.length === 3 && parts.every((part) => Number.isFinite(part)) ? parts : undefined;
};

/**
 * Text that reads over a button painted `color`, or none when the colour is
 * not one this can measure, where the theme's own text stays.
 */
export const inkOf = (color: string): string | undefined => {
  const rgb = channelsOf(color);
  if (rgb === undefined) return undefined;
  const [red = 0, green = 0, blue = 0] = rgb;
  return 0.299 * red + 0.587 * green + 0.114 * blue > 150 ? "#101322" : "#f2f4f8";
};

/** The button's tooltip, as `QuickReply.render` sets it. */
export const titleOf = (reply: Reply): string => reply.title || reply.message;

/**
 * What the button reads. taverne draws no Font Awesome, so a reply that names
 * an icon shows its label anyway rather than an empty button; the label falls
 * back to the set's name and number so that no button is nameless.
 */
export const labelOf = (reply: Reply, set: string, at: number): string =>
  reply.label || `${set} ${at + 1}`;
