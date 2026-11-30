import type { Html } from "@effect/ui/html";
import { Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { ChatPageMessage } from "../actions.ts";
import { isScript, type Listed, type Offer, type Option, offerOf, taken } from "./Completion.ts";
import { ScriptRun } from "./ScriptRun.ts";

/** What a script that has no chat with one character to run in reports. */
export const NEEDS_A_CARD = "A script runs in a chat with one character, not in a group chat.";

/** What a page holds besides the draft to complete a command and run a script. */
export const Composing = Schema.Struct({
  /** Where the caret stands in the draft, which the completion reads. */
  caret: Schema.Number,
  /** Which of the offered completions the keyboard stands on. */
  picked: Schema.Number,
  /** Whether the completion list is open, which Escape closes until the next edit. */
  completing: Schema.Boolean,
  /** Where the last completion taken left the caret, and how many were taken. */
  placed: Schema.Struct({ at: Schema.Number, step: Schema.Number }),
  /** The script the composer is running, which `runs` keys so each run starts over. */
  script: Schema.NullOr(Schema.String),
  runs: Schema.Number,
});
export type Composing = typeof Composing.Type;

/** A page that has run no script yet. */
export const composing: Composing = {
  caret: 0,
  picked: 0,
  completing: false,
  placed: { at: 0, step: 0 },
  script: null,
  runs: 0,
};

/** What a page forgets of a run it cannot pick up again, such as after Back. */
export const forgotten = { script: null, completing: false } as const;

/**
 * What starting `draft` as a script leaves in the model: an empty composer,
 * the script under way, and the completion list closed behind it.
 */
export const starting = (draft: string) => ({
  draft: "",
  notice: "",
  completing: false,
  picked: 0,
  script: draft,
  runs: (runs: number) => runs + 1,
});

/** What the completion reads of the model, and the command list it reads against. */
type Reading = { readonly draft: string; readonly caret: number; readonly completing: boolean };
type Commands = AsyncResult.AsyncResult<ReadonlyArray<Listed>, string>;

/** What the command input offers for the draft as it stands, if anything. */
export const offering = (model: Reading, commands: Commands): Offer | null =>
  model.completing
    ? offerOf(
        model.draft,
        model.caret,
        AsyncResult.getOrElse(commands, () => []),
      )
    : null;

/** What an edit of the draft leaves in the model, the completion reopened. */
export const typing = (text: string, caret: number) => ({
  draft: text,
  caret,
  picked: 0,
  completing: isScript(text),
});

/** Moving `by` places through what is offered, which wraps around the list. */
export const moving = (model: Reading, commands: Commands, by: number) => {
  const offer = offering(model, commands);
  return offer === null
    ? {}
    : { picked: (at: number) => (at + by + offer.options.length) % offer.options.length };
};

/** Taking the option at `index` of what is offered, caret and all. */
export const taking = (model: Reading, commands: Commands, index: number) => {
  const offer = offering(model, commands);
  const option: Option | undefined = offer?.options[index];
  if (offer === null || option === undefined) return {};
  const at = offer.at + option.insert.length;
  return {
    draft: taken(model.draft, offer, option),
    caret: at,
    picked: 0,
    placed: ({ step }: { readonly step: number }) => ({ at, step: step + 1 }),
  };
};

/**
 * The run the composer started, which lasts as long as it is on screen: the
 * dialogs and toasts a script asks for are the run's own, and the page hears
 * only how it ended and what `/setinput` wrote.
 */
export const Running = (
  h: Html.H<ChatPageMessage>,
  model: Composing,
  owner: { readonly card: string } | { readonly group: string },
  chat: string | undefined,
) => {
  if (model.script === null || chat === undefined || !("card" in owner)) return false;
  return ScriptRun(h, {
    key: `script-${model.runs}`,
    props: { card: owner.card, chat, script: model.script },
    onEmit: {
      Wrote: () => ChatPageMessage.ChangedChat(),
      Ended: () => ChatPageMessage.EndedScript(),
      Failed: ({ reason }) => ChatPageMessage.FailedScript({ reason }),
      RequestedDraft: ({ text }) => ChatPageMessage.ComposedDraft({ text }),
    },
  });
};
