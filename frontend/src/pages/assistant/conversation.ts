import { Schema } from "effect";
import type { Assistant_Said } from "../../api/generated.ts";

/** One field a proposal changes, as the server sent it. */
export const ProposedField = Schema.Struct({
  key: Schema.String,
  before: Schema.Json,
  after: Schema.Json,
});
export type ProposedField = typeof ProposedField.Type;

/** What a proposal changes: a character's card, or a new character without `card`. */
export const Target = Schema.Struct({
  area: Schema.Literal("character"),
  card: Schema.optional(Schema.String),
});
export type Target = typeof Target.Type;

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
  /** The card id applying wrote, which links to the character. */
  written: Schema.NullOr(Schema.String),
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

const outcome = (choice: Choice): string => {
  const what = `${choice.proposal.title || "a character"}: ${choice.proposal.summary}`;
  switch (choice.standing) {
    case "applied":
      return `[The user applied your proposal for ${what} Fields written: ${choice.kept.join(", ")}.]`;
    case "dismissed":
      return `[The user dismissed your proposal for ${what}]`;
    default:
      return `[Your proposal for ${what} is waiting for the user.]`;
  }
};

/**
 * The conversation as the server takes it. An answer carries what became of
 * its proposals, so the model knows what was written.
 */
export const linesOf = (turns: ReadonlyArray<Turn>): ReadonlyArray<Assistant_Said> =>
  turns
    .map((turn) => ({
      role: turn.role,
      text: [turn.text, ...turn.choices.map(outcome)].filter((part) => part !== "").join("\n\n"),
    }))
    .filter((line) => line.text !== "");

/** A field's value as text to read: a list one item per paragraph. */
export const shownValue = (value: Schema.Json): string =>
  Array.isArray(value)
    ? value.map((item) => (typeof item === "string" ? item : JSON.stringify(item))).join("\n\n")
    : typeof value === "string"
      ? value
      : JSON.stringify(value);

const labels: Readonly<Record<string, string>> = {
  name: "Name",
  description: "Description",
  personality: "Personality",
  scenario: "Scenario",
  first_mes: "First message",
  mes_example: "Example dialogue",
  alternate_greetings: "Alternate greetings",
  tags: "Tags",
  creator_notes: "Creator notes",
  system_prompt: "System prompt",
  post_history_instructions: "Post-history instructions",
  creator: "Creator",
  character_version: "Version",
};

export const labelOf = (key: string): string => labels[key] ?? key;
