import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Script_Listed } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";

/**
 * What the command input completes a draft against: a command's name, then
 * the `key=value` arguments that command reads.
 *
 * The shapes are the ones `GET /api/script/commands` serves, declared here
 * structurally so that the completion is a pure function of a draft and a
 * list, which is all a test needs.
 */
export interface Named {
  readonly name: string;
  readonly kind: string;
  readonly required: boolean;
  readonly values: ReadonlyArray<string>;
}

export interface Listed {
  readonly name: string;
  readonly command: string;
  readonly takes_text: boolean;
  readonly named: ReadonlyArray<Named>;
}

/** One thing the input offers. */
export interface Option {
  /** What the list shows. */
  readonly label: string;
  /** What is shown beside the label: an alias's command, or the argument's kind. */
  readonly hint: string;
  /** What takes the place of the word the user typed. */
  readonly insert: string;
}

/** What the input offers for the draft as it stands. */
export interface Offer {
  /** Where the word the options replace starts in the draft. */
  readonly at: number;
  /** The word itself, which may be empty. */
  readonly word: string;
  readonly options: ReadonlyArray<Option>;
}

/** How many options the list shows, so that it never covers the chat. */
const AT_MOST = 8;

/**
 * Whether Enter runs the draft as a script rather than sending it as a
 * message, which is SillyTavern's rule: a draft that starts with `/`.
 */
export const isScript = (draft: string): boolean => draft.trimStart().startsWith("/");

/** Where the command under `caret` starts: after the last `|` or newline. */
const segmentFrom = (draft: string, caret: number) => {
  const before = draft.slice(0, caret);
  return Math.max(before.lastIndexOf("|"), before.lastIndexOf("\n")) + 1;
};

const nameOption = (listed: Listed): Option => ({
  label: `/${listed.name}`,
  hint: listed.name === listed.command ? "" : `/${listed.command}`,
  insert: `/${listed.name}${listed.takes_text || listed.named.length > 0 ? " " : ""}`,
});

const argumentOption = (named: Named): Option => ({
  label: `${named.name}=`,
  hint: named.required ? `${named.kind}, needed` : named.kind,
  insert: `${named.name}=`,
});

const valueOption = (named: Named, value: string): Option => ({
  label: value,
  hint: named.name,
  insert: `${named.name}=${value}`,
});

/** The names that start with `word`, which the server already sorted. */
const names = (commands: ReadonlyArray<Listed>, word: string) =>
  commands
    .filter((listed) => listed.name.startsWith(word))
    .slice(0, AT_MOST)
    .map(nameOption);

/**
 * The arguments of `command` that the call has not written yet, or the values
 * of the one the word names when it carries its `=` already.
 */
const arguments_ = (command: Listed, written: string, word: string) => {
  const [key, typed] = word.split("=", 2);
  if (typed !== undefined) {
    const named = command.named.find((one) => one.name === key);
    return (named?.values ?? [])
      .filter((value) => value.startsWith(typed))
      .slice(0, AT_MOST)
      .map((value) => valueOption(named as Named, value));
  }
  return command.named
    .filter((named) => !written.includes(`${named.name}=`) && named.name.startsWith(word))
    .slice(0, AT_MOST)
    .map(argumentOption);
};

/**
 * What the input offers for `draft` with the caret at `caret`, or `null` when
 * it offers nothing: the draft is no script, or the caret sits past the
 * command's arguments in its unnamed text.
 */
export const offerOf = (
  draft: string,
  caret: number,
  commands: ReadonlyArray<Listed>,
): Offer | null => {
  const from = segmentFrom(draft, caret);
  const segment = draft.slice(from, caret);
  const typing = /^(\s*)\/(\S*)$/.exec(segment);
  if (typing !== null) {
    const word = `/${typing[2] ?? ""}`;
    const options = names(commands, typing[2] ?? "");
    return options.length === 0 ? null : { at: from + (typing[1]?.length ?? 0), word, options };
  }
  const written = /^\s*\/(\S+)\s/.exec(segment);
  if (written === null) return null;
  const command = commands.find((listed) => listed.name === written[1]);
  if (command === undefined || command.named.length === 0) return null;
  const spaced = segment.lastIndexOf(" ") + 1;
  const word = segment.slice(spaced);
  const options = arguments_(command, segment, word);
  return options.length === 0 ? null : { at: from + spaced, word, options };
};

/** The draft with `option` in the place of the word `offer` names. */
export const taken = (draft: string, offer: Offer, option: Option): string =>
  draft.slice(0, offer.at) + option.insert + draft.slice(offer.at + offer.word.length);

/**
 * Every name a script can call and what it reads, which the command input
 * completes a draft against. The registry is fixed while the server runs, so
 * this is read once and kept.
 */
export class ScriptCommands extends Query.Service<ScriptCommands>()("queries/ScriptCommands", {
  success: Schema.Array(Script_Listed),
  error: Schema.String,
  staleTime: "1 hour",
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.listScriptCommands(undefined));
    }),
  );
}
