import type { Html } from "@effect/ui/html";
import { Plus, X } from "lucide";
import { cn } from "../../components/ui/cn.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { input, Panel, quietButton } from "../../components/ui/Panel.ts";
import type { CardData } from "../../queries/characters/ReadCard.ts";
import { CharacterMessage } from "./actions.ts";

/** One text field of a V2 card, by its key in `data`. */
export interface TextField {
  readonly key: string;
  readonly label: string;
  readonly hint: string;
  readonly rows: number;
}

/** The fields that make up who the character is and where the story starts. */
export const story: ReadonlyArray<TextField> = [
  {
    key: "description",
    label: "Description",
    hint: "Who they are, how they look, what they want.",
    rows: 8,
  },
  {
    key: "personality",
    label: "Personality",
    hint: "A short summary of their temperament.",
    rows: 3,
  },
  { key: "scenario", label: "Scenario", hint: "The situation the chat opens in.", rows: 3 },
  {
    key: "mes_example",
    label: "Example dialogue",
    hint: "Lines that show their voice, each block after <START>.",
    rows: 6,
  },
];

/** What the card's creator tells the people who use it, in Markdown and HTML. */
export const notes: TextField = {
  key: "creator_notes",
  label: "Creator notes",
  hint: "Shown to people, never sent to the model.",
  rows: 4,
};

/** The fields most cards leave empty: prompt overrides and credits. */
export const advanced: ReadonlyArray<TextField> = [
  {
    key: "system_prompt",
    label: "System prompt",
    hint: "Replaces the preset's main prompt for this character.",
    rows: 4,
  },
  {
    key: "post_history_instructions",
    label: "Post-history instructions",
    hint: "Sent after the chat, closest to the reply.",
    rows: 3,
  },
  { key: "creator", label: "Creator", hint: "", rows: 1 },
  { key: "character_version", label: "Version", hint: "", rows: 1 },
];

/** A card field's value as the editor shows it: the draft's when it has one. */
export const fieldOf = (card: CardData, draft: CardData, key: string) => draft[key] ?? card[key];

/** A field's text, or empty when it holds something else. */
export const textOf = (value: unknown): string => (typeof value === "string" ? value : "");

/** A field's list of texts, or an empty list when it holds something else. */
export const textsOf = (value: unknown): ReadonlyArray<string> =>
  Array.isArray(value) ? value.filter((item): item is string => typeof item === "string") : [];

type H = Html.H<CharacterMessage>;

const Label = (h: H, field: TextField) =>
  h.span
    .class(cn("flex items-baseline justify-between gap-3"))
    .children(
      h.span.class(cn("text-sm font-medium")).children(field.label),
      field.hint !== "" && h.span.class(cn("text-xs text-muted-foreground")).children(field.hint),
    );

/** A labelled box for one text field. */
export const Field = (h: H, field: TextField, value: string) =>
  h.label.class(cn("flex flex-col gap-1.5")).children(
    Label(h, field),
    field.rows === 1
      ? h.input
          .class(input)
          .value(value)
          .on("input", ({ value }) => CharacterMessage.UpdatedField({ key: field.key, value }))
      : h.textarea
          .class(cn(input, "h-auto py-2 leading-6"))
          .attr("rows", String(field.rows))
          .value(value)
          .on("input", ({ value }) => CharacterMessage.UpdatedField({ key: field.key, value })),
  );

/** The first message and the alternate greetings a new chat can open with. */
export const Greetings = (h: H, first: string, alternates: ReadonlyArray<string>) =>
  Panel(h, "Greetings", "A new chat opens with the first; the others are its swipes.").children(
    Field(h, { key: "first_mes", label: "First message", hint: "", rows: 6 }, first),
    ...alternates.map((text, index) =>
      h.div.class(cn("flex flex-col gap-1.5")).children(
        h.span.class(cn("flex items-center justify-between text-sm font-medium")).children(
          `Alternate greeting ${index + 1}`,
          h.button
            .class(cn(quietButton, "h-7 px-2"))
            .attrs({ type: "button", "aria-label": `Remove greeting ${index + 1}` })
            .on("click", CharacterMessage.ClickedRemoveGreeting({ index }))
            .children(Icon(h, X, "size-4")),
        ),
        h.textarea
          .class(cn(input, "h-auto py-2 leading-6"))
          .attrs({ rows: "4", "aria-label": `Alternate greeting ${index + 1}` })
          .value(text)
          .on("input", ({ value }) => CharacterMessage.UpdatedGreeting({ index, text: value })),
      ),
    ),
    h.button
      .class(cn(quietButton, "self-start"))
      .attr("type", "button")
      .on("click", CharacterMessage.ClickedAddGreeting())
      .children(Icon(h, Plus, "size-4"), "Add greeting"),
  );

/** The lorebook a card links (`extensions.world`), the draft's when it has one. */
export const worldOf = (card: CardData, draft: CardData): string => {
  const linked = (data: CardData) => {
    const extensions = data.extensions;
    return typeof extensions === "object" && extensions !== null && !Array.isArray(extensions)
      ? (extensions as { readonly world?: unknown }).world
      : undefined;
  };
  return textOf(linked(draft) ?? linked(card));
};

/** The options of the lorebook picker: none, the linked one when the list lacks it, then the list. */
export const worldOptions = (
  names: ReadonlyArray<string> | undefined,
  current: string,
): ReadonlyArray<{ readonly value: string; readonly label: string }> => [
  { value: "", label: "None" },
  ...(current !== "" && !(names ?? []).includes(current)
    ? [{ value: current, label: names === undefined ? current : `${current} (missing)` }]
    : []),
  ...(names ?? []).map((name) => ({ value: name, label: name })),
];

/** The picker for the lorebook every chat with the character draws on. */
export const WorldPicker = (h: H, names: ReadonlyArray<string> | undefined, current: string) =>
  h.label.class(cn("flex flex-col gap-1.5")).children(
    h.span
      .class(cn("flex items-baseline justify-between gap-3"))
      .children(
        h.span.class(cn("text-sm font-medium")).children("Lorebook"),
        h.span
          .class(cn("text-xs text-muted-foreground"))
          .children("Every chat with them draws on it."),
      ),
    h.select
      .class(cn(input, "px-2"))
      .value(current)
      .on("change", ({ value }) => CharacterMessage.PickedWorld({ name: value }))
      .children(
        ...worldOptions(names, current).map((option) =>
          h.option.attr("value", option.value).children(option.label),
        ),
      ),
  );
