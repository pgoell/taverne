import { Schema } from "effect";
import type { Assistant_Said } from "../../api/generated.ts";
import { mergeKeepingExisting } from "./proposal/diff.ts";
import { isEmpty, isLong, labelOf, shownField, shownValue } from "./proposal/format.ts";
import { Target } from "./proposal/targets.ts";

export { isEmpty, isLong, labelOf, shownField, shownValue };

/** One field a proposal changes, as the server sent it. */
export const ProposedField = Schema.Struct({
  key: Schema.String,
  before: Schema.Json,
  after: Schema.Json,
});
export type ProposedField = typeof ProposedField.Type;

/** A change the assistant proposed. */
export const Proposal = Schema.Struct({
  id: Schema.String,
  target: Target,
  title: Schema.String,
  summary: Schema.String,
  fields: Schema.Array(ProposedField),
});
export type Proposal = typeof Proposal.Type;

/** Where a proposal stands with the user. */
export const Standing = Schema.Literals(["open", "applying", "applied", "dismissed"]);
export type Standing = typeof Standing.Type;

/** A proposal, the fields the user keeps of it, and what became of it. */
export const Choice = Schema.Struct({
  proposal: Proposal,
  kept: Schema.Array(Schema.String),
  standing: Standing,
  error: Schema.String,
  /** What applying wrote, such as the card id of a character, new or not. */
  written: Schema.NullOr(Schema.String),
  /** Field keys already written across one or more applies. */
  appliedKeys: Schema.optionalKey(Schema.Array(Schema.String)),
  /** User inline edits overriding a proposed field's `after` value before apply. */
  edits: Schema.optionalKey(Schema.Record(Schema.String, Schema.Json)),
});
export type Choice = typeof Choice.Type;

/** A call the assistant made, as the user is shown it. */
export const Call = Schema.Struct({ shown: Schema.String, error: Schema.NullOr(Schema.String) });
export type Call = typeof Call.Type;

/** One message of the conversation, with the calls and proposals an answer made. */
export const Turn = Schema.Struct({
  role: Schema.Literals(["user", "assistant"]),
  text: Schema.String,
  calls: Schema.Array(Call),
  choices: Schema.Array(Choice),
});
export type Turn = typeof Turn.Type;

/** Scope parameters identifying which conversation thread to load and save. */
export interface ScopeProps {
  readonly card: string | null;
  readonly group: string | null;
  readonly chat: string | null;
  readonly world: string | null;
}

/** Stable conversation scope key, or `null` for the default global conversation. */
export const scopeKeyOf = (scope: ScopeProps): string | null => {
  const parts: Array<string> = [];
  if (scope.card !== null && scope.card !== "") parts.push(`card:${scope.card}`);
  if (scope.group !== null && scope.group !== "") parts.push(`group:${scope.group}`);
  if (scope.chat !== null && scope.chat !== "") parts.push(`chat:${scope.chat}`);
  if (scope.world !== null && scope.world !== "") parts.push(`world:${scope.world}`);
  return parts.length === 0 ? null : parts.join("|");
};

/** The value to apply for `field`, honoring any inline edit by the user. */
export const effectiveAfter = (choice: Choice, field: ProposedField): Schema.Json =>
  choice.edits !== undefined && Object.hasOwn(choice.edits, field.key)
    ? (choice.edits[field.key] ?? field.after)
    : field.after;

/** Field keys already applied on `choice`. */
export const appliedKeysOf = (choice: Choice): ReadonlyArray<string> =>
  choice.appliedKeys ?? (choice.standing === "applied" ? choice.kept : []);

/** Fields of `choice` not yet written to disk. */
export const remainingFieldsOf = (choice: Choice): ReadonlyArray<ProposedField> => {
  const done = new Set(appliedKeysOf(choice));
  return choice.proposal.fields.filter((field) => !done.has(field.key));
};

/** An answer that has nothing in it yet. */
export const silent = (turn: Turn): boolean =>
  turn.role === "assistant" &&
  turn.text === "" &&
  turn.calls.length === 0 &&
  turn.choices.length === 0;

/**
 * Normalizes turns for storage or restore: drops empty answers and resets
 * in-flight `"applying"` choices back to `"open"`.
 */
export const kept = (turns: ReadonlyArray<Turn>): ReadonlyArray<Turn> =>
  turns
    .filter((turn) => !silent(turn))
    .map((turn) => ({
      ...turn,
      choices: turn.choices.map((choice) =>
        choice.standing === "applying"
          ? { ...choice, standing: "open" as const, error: "" }
          : { ...choice, error: "" },
      ),
    }));

export const said = (text: string): Turn => ({ role: "user", text, calls: [], choices: [] });

export const answering = (): Turn => ({ role: "assistant", text: "", calls: [], choices: [] });

/** `turns` with the last one, the answer under way, changed by `change`. */
export const toAnswer = (
  turns: ReadonlyArray<Turn>,
  change: (turn: Turn) => Turn,
): ReadonlyArray<Turn> => turns.map((turn, at) => (at === turns.length - 1 ? change(turn) : turn));

/** A new proposal, every field it changes kept. */
export const choiceOf = (proposal: Proposal): Choice => ({
  proposal,
  kept: proposal.fields.map((field) => field.key),
  standing: "open",
  error: "",
  written: null,
});

/** `turns` with the choice of proposal `id` changed by `change`. */
export const toChoice = (
  turns: ReadonlyArray<Turn>,
  id: string,
  change: (choice: Choice) => Choice,
): ReadonlyArray<Turn> =>
  turns.map((turn) =>
    turn.choices.some((choice) => choice.proposal.id === id)
      ? {
          ...turn,
          choices: turn.choices.map((choice) =>
            choice.proposal.id === id ? change(choice) : choice,
          ),
        }
      : turn,
  );

export const findChoice = (turns: ReadonlyArray<Turn>, id: string): Choice | undefined =>
  turns.flatMap((turn) => turn.choices).find((choice) => choice.proposal.id === id);

/** Updates a choice's inline edit map with a merged list that keeps all `before` items. */
export const withKeptExistingItems = (choice: Choice, key: string): Choice => {
  const field = choice.proposal.fields.find((item) => item.key === key);
  if (field === undefined || !Array.isArray(field.before)) return choice;
  const current = effectiveAfter(choice, field);
  if (!Array.isArray(current)) return choice;
  const merged = mergeKeepingExisting(field.before, current);
  return {
    ...choice,
    edits: { ...choice.edits, [key]: merged },
  };
};

/**
 * Merges incoming server turns with local turns so background refreshes do not
 * clobber unsaved checkbox selections, inline edits, apply errors, or
 * in-flight `"applying"` states on matching open proposals.
 */
export const mergeRemoteTurns = (
  local: ReadonlyArray<Turn>,
  remote: ReadonlyArray<Turn>,
): ReadonlyArray<Turn> => {
  const localChoices = new Map<string, Choice>();
  for (const turn of local) {
    for (const choice of turn.choices) {
      localChoices.set(choice.proposal.id, choice);
    }
  }
  return remote.map((turn) => ({
    ...turn,
    choices: turn.choices.map((choice) => {
      const mine = localChoices.get(choice.proposal.id);
      if (mine === undefined || choice.standing !== "open") return choice;
      return {
        ...choice,
        kept: mine.kept,
        standing: mine.standing === "applying" ? "applying" : choice.standing,
        error: mine.error,
        ...(mine.edits === undefined ? {} : { edits: mine.edits }),
      };
    }),
  }));
};

/**
 * Resolves a 409 save conflict by preserving resolved proposal states from the
 * remote conversation while keeping local turns (or appending remote turns if
 * the remote conversation advanced further).
 */
export const mergeConflictTurns = (
  remote: ReadonlyArray<Turn>,
  local: ReadonlyArray<Turn>,
): ReadonlyArray<Turn> => {
  if (local.length === 0) return [];
  const remoteChoices = new Map<string, Choice>();
  for (const turn of remote) {
    for (const choice of turn.choices) {
      remoteChoices.set(choice.proposal.id, choice);
    }
  }
  const merged = local.map((turn) => ({
    ...turn,
    choices: turn.choices.map((choice) => {
      const theirs = remoteChoices.get(choice.proposal.id);
      if (theirs === undefined) return choice;
      if (choice.standing === "open" && theirs.standing !== "open") return theirs;
      return choice;
    }),
  }));
  return kept(merged);
};

const MAX_DIGEST_FIELD_CHARS = 500;

const clipDigest = (text: string): string =>
  text.length > MAX_DIGEST_FIELD_CHARS ? `${text.slice(0, MAX_DIGEST_FIELD_CHARS)}…` : text;

const fieldDigest = (choice: Choice): string =>
  choice.proposal.fields
    .map((field) => {
      const shown = clipDigest(
        shownField(field.key, effectiveAfter(choice, field), choice.proposal.target.area),
      );
      return `${field.key}=${JSON.stringify(shown)}`;
    })
    .join("; ");

const outcome = (choice: Choice): string => {
  const what = `${choice.proposal.title}: ${choice.proposal.summary}`;
  switch (choice.standing) {
    case "applied": {
      const writtenKeys = appliedKeysOf(choice);
      const targetNote =
        choice.written !== null && choice.written !== "" ? ` (target id: ${choice.written})` : "";
      return `[The user applied your proposal for ${what}${targetNote} Fields written: ${writtenKeys.join(", ")}.]`;
    }
    case "dismissed":
      return `[The user dismissed your proposal for ${what} Proposed fields were: ${fieldDigest(choice)}]`;
    default:
      return `[Your proposal for ${what} is waiting for the user. Proposed fields: ${fieldDigest(choice)}]`;
  }
};

/**
 * The conversation as the server takes it. An answer carries what became of
 * its proposals and a compact digest of unapplied proposals so follow-up turns
 * can refine them.
 */
export const linesOf = (turns: ReadonlyArray<Turn>): ReadonlyArray<Assistant_Said> =>
  turns
    .map((turn) => ({
      role: turn.role,
      text: [turn.text, ...turn.choices.map(outcome)].filter((part) => part !== "").join("\n\n"),
    }))
    .filter((line) => line.text !== "");
