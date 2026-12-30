import type { Schema } from "effect";
import type { Target } from "./targets.ts";

/** Whether a field value represents an empty / cleared value. */
export const isEmpty = (value: Schema.Json): boolean =>
  value === "" || value === null || (Array.isArray(value) && value.length === 0);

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

const globalNamed: Readonly<Record<string, Readonly<Record<number, string>>>> = {
  placement: {
    1: "Your messages",
    2: "Replies",
    3: "Slash commands",
    5: "World info",
    6: "Reasoning",
  },
  substituteRegex: { 0: "None", 1: "Raw", 2: "Escaped" },
  selectiveLogic: { 0: "AND ANY", 1: "NOT ALL", 2: "NOT ANY", 3: "AND ALL" },
  injection_position: { 0: "In prompt order", 1: "In chat at depth" },
};

const areaNamed: Readonly<
  Partial<Record<Target["area"], Readonly<Record<string, Readonly<Record<number, string>>>>>>
> = {
  lorebook_entry: {
    position: {
      0: "Before character",
      1: "After character",
      2: "Before author's note",
      3: "After author's note",
      4: "At depth",
      5: "Before examples",
      6: "After examples",
      7: "Outlet",
    },
    role: { 0: "System", 1: "User", 2: "Assistant" },
  },
  persona: {
    position: {
      0: "In prompt",
      1: "After character",
      2: "Top of author's note",
      3: "Bottom of author's note",
      4: "At depth",
      9: "Nowhere",
    },
    role: { 0: "System", 1: "User", 2: "Assistant" },
  },
};

/** A field's value as text to read, mapping numeric enums per target area. */
export const shownField = (key: string, value: Schema.Json, area?: Target["area"]): string =>
  Array.isArray(value)
    ? value.map((item) => shownField(key, item, area)).join(", ")
    : typeof value === "number"
      ? ((area === undefined ? undefined : areaNamed[area]?.[key]?.[value]) ??
        globalNamed[key]?.[value] ??
        shownValue(value))
      : shownValue(value);

/** Whether a list reads better one item to a block than on one line, as greetings do and keys do not. */
export const isLong = (value: Schema.Json): boolean =>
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
  world: "Lorebook",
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
  selectiveLogic: "Secondary logic",
  disable: "Disabled",
  order: "Order",
  position: "Position",
  depth: "Depth",
  outletName: "Outlet name",
  probability: "Probability",
  useProbability: "Use probability",
  excludeRecursion: "Not set off by other entries",
  preventRecursion: "Does not set off other entries",
  ignoreBudget: "Ignore token budget",
  sticky: "Sticky",
  cooldown: "Cooldown",
  delay: "Delay",
  group: "Group",
  role: "Role",
  enabled: "On",
  injection_position: "Place",
  injection_depth: "Injection depth",
  injection_order: "Injection order",
  forbid_overrides: "Forbid overrides",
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
