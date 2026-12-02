import { Schema } from "effect";
import type { Assistant_Said } from "../../api/generated.ts";
import { Target } from "./targets.ts";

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

/** An answer that has nothing in it yet. */
export const silent = (turn: Turn): boolean =>
  turn.role === "assistant" &&
  turn.text === "" &&
  turn.calls.length === 0 &&
  turn.choices.length === 0;

/**
 * The turns as they are kept: no answer that has nothing in it, and a
 * proposal this page was applying left open, since the save cannot know how
 * applying ends.
 */
export const kept = (turns: ReadonlyArray<Turn>): ReadonlyArray<Turn> =>
  turns
    .filter((turn) => !silent(turn))
    .map((turn) => ({
      ...turn,
      choices: turn.choices.map((choice) =>
        choice.standing === "applying" ? { ...choice, standing: "open" as const } : choice,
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

const outcome = (choice: Choice): string => {
  const what = `${choice.proposal.title}: ${choice.proposal.summary}`;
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

/** A field's value as text to read: a list one item per paragraph, a flag on or off. */
export const shownValue = (value: Schema.Json): string =>
  Array.isArray(value)
    ? value.map(shownValue).join("\n\n")
    : typeof value === "string"
      ? value
      : typeof value === "boolean"
        ? value
          ? "On"
          : "Off"
        : JSON.stringify(value);

const named: Readonly<Record<string, Readonly<Record<number, string>>>> = {
  placement: {
    1: "Your messages",
    2: "Replies",
    3: "Slash commands",
    5: "World info",
    6: "Reasoning",
  },
  substituteRegex: { 0: "None", 1: "Raw", 2: "Escaped" },
};

/** A field's value as text to read, a number the field names shown by its name. */
export const shownField = (key: string, value: Schema.Json): string =>
  Array.isArray(value)
    ? value.map((item) => shownField(key, item)).join(", ")
    : typeof value === "number"
      ? (named[key]?.[value] ?? shownValue(value))
      : shownValue(value);

/** Whether a list reads better one item to a block than on one line, as greetings do and keys do not. */
export const isLong = (value: Schema.Json): value is ReadonlyArray<Schema.Json> =>
  Array.isArray(value) &&
  value.some((item) => typeof item === "string" && (item.length > 80 || item.includes("\n")));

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
  comment: "Title",
  key: "Keys",
  keysecondary: "Secondary keys",
  content: "Content",
  constant: "Always on",
  selective: "Selective",
  disable: "Disabled",
  order: "Order",
  position: "Position",
  depth: "Depth",
  probability: "Probability",
  useProbability: "Use probability",
  excludeRecursion: "Not set off by other entries",
  preventRecursion: "Does not set off other entries",
  group: "Group",
  role: "Role",
  enabled: "On",
  temperature: "Temperature",
  top_p: "Top P",
  top_k: "Top K",
  min_p: "Min P",
  frequency_penalty: "Frequency penalty",
  presence_penalty: "Presence penalty",
  repetition_penalty: "Repetition penalty",
  openai_max_context: "Context length",
  openai_max_tokens: "Reply length",
  assistant_prefill: "Assistant prefill",
  scriptName: "Name",
  findRegex: "Find",
  replaceString: "Replace with",
  trimStrings: "Trim out",
  placement: "Applies to",
  disabled: "Disabled",
  markdownOnly: "Only what is shown",
  promptOnly: "Only what the model is sent",
  runOnEdit: "Runs on edit",
  substituteRegex: "Macros in the pattern",
  label: "Label",
  title: "Title",
  message: "Message",
  showLabel: "Show label",
  isHidden: "Hidden",
  executeOnStartup: "Runs on startup",
  executeOnUser: "Runs after your message",
  executeOnAi: "Runs after a reply",
  executeOnChatChange: "Runs on chat change",
  executeOnNewChat: "Runs on a new chat",
  executeBeforeGeneration: "Runs before a reply",
  lorebook: "Lorebook",
};

export const labelOf = (key: string): string => labels[key] ?? key;
