import { Command, Component, Head } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { ArrowUp, Check, CircleAlert, Plus, Square, WandSparkles } from "lucide";
import { Taverne } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { glass } from "../../components/ui/glass.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { input, quietButton } from "../../components/ui/Panel.ts";
import { ReadCard } from "../../queries/characters/ReadCard.ts";
import { Prose, render } from "../chat/messages/prose/Prose.ts";
import {
  ApplyChange,
  AskAssistant,
  AssistantMessage,
  applying,
  ReadConversation,
  SaveConversation,
  type Stored,
} from "./actions.ts";
import {
  answering,
  type Call,
  choiceOf,
  findChoice,
  kept,
  linesOf,
  said,
  silent,
  type Turn,
  Turn as TurnSchema,
  toAnswer,
  toChoice,
} from "./conversation.ts";
import { ProposalCard } from "./Proposal.ts";

const AssistantModel = Schema.Struct({
  turns: Schema.Array(TurnSchema),
  draft: Schema.String,
  asking: Schema.Boolean,
  thinking: Schema.Boolean,
  error: Schema.String,
  /** The revision of the saved conversation `turns` were read from or saved as. */
  revision: Schema.String,
  /** Whether the saved conversation was read, without which a save would replace it unseen. */
  read: Schema.Boolean,
});
type AssistantModel = typeof AssistantModel.Type;

const AssistantDef = Html.component({
  name: "AssistantPage",
  props: Schema.Struct({
    card: Schema.NullOr(Schema.String),
    chat: Schema.NullOr(Schema.String),
    world: Schema.NullOr(Schema.String),
  }),
  model: AssistantModel,
  message: AssistantMessage,
  queries: {
    card: {
      query: ReadCard,
      args: ({ props }) => (props.card === null ? undefined : { card: props.card }),
    },
    stored: {
      query: ReadConversation,
      args: () => ({}),
      onChange: () => AssistantMessage.ChangedStoredConversation(),
    },
  },
  restore: (model) => ({ ...model, asking: false, thinking: false, read: false }),
});

type H = Html.H<AssistantMessage>;

const touchFirst = () =>
  globalThis.matchMedia?.("(hover: none) and (pointer: coarse)").matches ?? false;

const suggestions = (
  name: string | null,
  chat: string | null,
  world: string | null,
): ReadonlyArray<string> => {
  if (world !== null) {
    return [
      `Review the lorebook "${world}" and tighten overlapping keywords.`,
      `Add a new entry to "${world}" for a recurring location or faction.`,
      `Trim verbose entries in "${world}" to save context tokens while keeping every fact.`,
    ];
  }
  if (name !== null && chat !== null) {
    return [
      `Read this chat with ${name} and propose lorebook entries for new NPCs or places we introduced.`,
      `Update ${name}'s scenario or description to reflect what happened in this chat.`,
      `Give ${name} two more alternate greetings that open in different places.`,
    ];
  }
  if (name !== null) {
    return [
      `Give ${name} two more alternate greetings that open in different places.`,
      `Tighten ${name}'s description and keep every fact.`,
      `Write example dialogue that shows how ${name} talks.`,
    ];
  }
  return [
    "Create a new character: a retired starship pilot who runs a noodle bar on a space station.",
    "Add a lorebook entry for the station's noodle bar, keyed on noodles and bar.",
    "Read my prompts and lower the temperature if it is above 1.",
    "Make a regex script that removes asterisks from replies.",
  ];
};

const emptyHeading = (name: string | null, chat: string | null, world: string | null) => {
  if (world !== null) return `What should change in ${world}?`;
  if (name !== null && chat !== null) return `Work on ${name} and this chat`;
  if (name !== null) return `What should change about ${name}?`;
  return "What should we make?";
};

const Empty = (
  h: H,
  name: string | null,
  chat: string | null,
  world: string | null,
  ready: boolean,
) =>
  h.div
    .class(cn("m-auto flex max-w-xl flex-col items-center gap-4 px-2 py-8 text-center"))
    .children(
      h.span
        .class(
          cn("flex size-12 items-center justify-center rounded-full bg-primary/15 text-primary"),
        )
        .children(Icon(h, WandSparkles, "size-6")),
      h.h2.class(cn("font-serif text-xl")).children(emptyHeading(name, chat, world)),
      h.p
        .class(cn("text-sm text-muted-foreground"))
        .children(
          "The assistant uses your chat connection. It reads your characters, chats, lorebooks, prompts, regex scripts, quick replies and personas, and every change waits for you to apply it.",
        ),
      h.div
        .class(cn("flex w-full flex-col gap-2"))
        .children(
          ...suggestions(name, chat, world).map((text) =>
            h.button
              .class(
                cn(
                  "rounded-lg border border-border bg-black/15 px-3 py-2.5 text-left text-sm transition-colors hover:bg-accent",
                ),
              )
              .attr("type", "button")
              .disabled(!ready)
              .on("click", AssistantMessage.ClickedSuggestion({ text }))
              .children(text),
          ),
        ),
    );

const CallChip = (h: H, call: Call) =>
  h.li
    .class(
      cn(
        "inline-flex items-center gap-1.5 rounded-full border border-border bg-black/20 px-2.5 py-1 text-xs text-muted-foreground",
        call.error !== null && "border-destructive/40 text-destructive",
      ),
    )
    .attr("title", call.error ?? call.shown)
    .children(Icon(h, call.error === null ? Check : CircleAlert, "size-3.5"), call.shown);

const Waiting = (h: H, thinking: boolean) =>
  h.p
    .class(cn("flex items-center gap-2 text-sm text-muted-foreground"))
    .attr("role", "status")
    .children(
      h.span.class(cn("size-2 animate-pulse rounded-full bg-primary")),
      thinking ? "Thinking…" : "Working…",
    );

const TurnView = (h: H, turn: Turn, last: boolean, model: AssistantModel) =>
  turn.role === "user"
    ? h.div
        .class(
          cn(
            "ml-auto max-w-[85%] rounded-2xl rounded-br-sm bg-primary/20 px-4 py-2.5 text-sm leading-6 whitespace-pre-wrap break-words",
          ),
        )
        .children(turn.text)
    : h.div.class(cn("flex min-w-0 flex-col gap-3")).children(
        turn.calls.length > 0 &&
          h.ul
            .class(cn("flex flex-wrap gap-1.5"))
            .attr("aria-label", "What the assistant looked at")
            .children(...turn.calls.map((call) => CallChip(h, call))),
        turn.text !== "" && Prose(h, render(turn.text, "blocked"), "min-w-0 text-sm leading-6"),
        ...turn.choices.map((choice) => ProposalCard(h, choice)),
        last && model.asking && Waiting(h, model.thinking),
      );

/**
 * Whether the page has seen the saved conversation, so that a save cannot
 * replace it unseen: read since the page started, or restored with the
 * revision the cached read holds.
 */
const readyOf = (model: AssistantModel, stored: AsyncResult.AsyncResult<Stored, string>) =>
  model.read ||
  (AsyncResult.isSuccess(stored) && !stored.waiting && stored.value.revision === model.revision);

const roundButton =
  "flex size-11 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground transition-colors hover:bg-primary/90 disabled:opacity-40";

const Composer = (h: H, model: AssistantModel, ready: boolean) =>
  h.form
    .class(
      cn(
        "flex shrink-0 items-end gap-2 border-t border-border p-2 sm:p-3 sm:px-[max(0.75rem,calc((100%-48rem)/2))]",
      ),
    )
    .on("submit", AssistantMessage.RequestedSend(), { preventDefault: true })
    .children(
      h.textarea
        .class(cn(input, "h-auto max-h-48 min-h-11 resize-none py-2.5 leading-6"))
        .attrs({
          "aria-label": "Ask the assistant",
          placeholder: "Ask for something new, or a change…",
          rows: String(Math.min(6, Math.max(1, model.draft.split("\n").length))),
        })
        .value(model.draft)
        .on("input", ({ value }) => AssistantMessage.UpdatedDraft({ text: value }))
        .on(
          "keydown",
          ({ key, shift, composing }) =>
            key === "Enter" && !shift && !composing && !touchFirst()
              ? AssistantMessage.RequestedSend()
              : undefined,
          { preventDefault: true },
        ),
      model.asking
        ? h.button
            .class(cn(roundButton))
            .attrs({ type: "button", "aria-label": "Stop" })
            .on("click", AssistantMessage.ClickedStop())
            .children(Icon(h, Square, "size-4 fill-current"))
        : h.button
            .class(cn(roundButton))
            .attrs({ type: "submit", "aria-label": "Send" })
            .disabled(!ready || model.draft.trim() === "")
            .children(Icon(h, ArrowUp, "size-5")),
    );

const ContextBadge = (h: H, label: string | null) =>
  label !== null &&
  h.span
    .class(
      cn("min-w-0 truncate rounded-full bg-black/25 px-2.5 py-0.5 text-xs text-muted-foreground"),
    )
    .children(label);

const view = AssistantDef.fragment((h, model: AssistantModel) => {
  const data = AsyncResult.getOrElse(h.queries.card, () => undefined);
  const name =
    h.props.card === null
      ? null
      : typeof data?.name === "string" && data.name !== ""
        ? data.name
        : h.props.card;
  const scopeLabel =
    h.props.world ?? (name !== null && h.props.chat !== null ? `${name} · ${h.props.chat}` : name);
  return h.main.class(cn(glass, "flex min-w-0 flex-1 flex-col overflow-hidden")).children(
    h.header
      .class(cn("flex h-14 shrink-0 items-center gap-2 border-b border-border px-3 sm:px-5"))
      .children(
        Icon(h, WandSparkles, "size-5 text-primary"),
        h.h1.class(cn("font-serif text-lg")).children("Assistant"),
        ContextBadge(h, scopeLabel),
        h.span.class(cn("flex-1")),
        model.turns.length > 0 &&
          h.button
            .class(quietButton)
            .attr("type", "button")
            .disabled(model.asking)
            .on("click", AssistantMessage.ClickedNewConversation())
            .children(
              Icon(h, Plus, "size-4"),
              h.span.class(cn("hidden sm:inline")).children("New"),
            ),
      ),
    h.div
      .class(cn("flex min-h-0 flex-1 flex-col overflow-y-auto"))
      .children(
        model.turns.length === 0
          ? Empty(h, name, h.props.chat, h.props.world, readyOf(model, h.queries.stored))
          : h.div
              .class(cn("mx-auto flex w-full max-w-3xl flex-col gap-5 p-3 sm:p-5"))
              .children(
                ...model.turns.map((turn, at) =>
                  TurnView(h, turn, at === model.turns.length - 1, model),
                ),
                model.error !== "" &&
                  h.p
                    .class(cn("text-sm text-destructive"))
                    .attr("role", "alert")
                    .children(model.error),
              ),
      ),
    AsyncResult.isFailure(h.queries.stored) &&
      h.p
        .class(cn("px-3 pt-2 text-sm text-destructive sm:px-5"))
        .attr("role", "alert")
        .children("The saved conversation could not be read, so the assistant waits."),
    Composer(h, model, readyOf(model, h.queries.stored)),
  );
});

const sending = (
  model: AssistantModel,
  ready: boolean,
  scope: {
    readonly card: string | null;
    readonly chat: string | null;
    readonly world: string | null;
  },
  text: string,
) => {
  if (!ready || model.asking || text.trim() === "") return undefined;
  const turns = [...model.turns, said(text.trim())];
  return {
    turns: [...turns, answering()],
    command: AskAssistant.make({
      messages: linesOf(turns),
      card: scope.card,
      chat: scope.chat,
      world: scope.world,
    }),
  };
};

const saving = (model: AssistantModel, turns: ReadonlyArray<Turn>) =>
  SaveConversation.make({ turns: kept(turns), base: model.revision });

const quieted = (turns: ReadonlyArray<Turn>) =>
  turns.filter((turn, at) => at < turns.length - 1 || !silent(turn));

/** The assistant: a conversation that reads the app and proposes changes to apply. */
export const AssistantPageNoDeps = AssistantDef.make({
  init: () => ({
    turns: [],
    draft: "",
    asking: false,
    thinking: false,
    error: "",
    revision: "",
    read: false,
  }),
  update: {
    UpdatedDraft: ($, { text }) => $.evolve({ draft: text }),
    RequestedSend: ($) => {
      const sent = sending($.model, readyOf($.model, $.queries.stored), $.props, $.model.draft);
      return sent === undefined
        ? $.model
        : $.evolve({ turns: sent.turns, draft: "", asking: true, error: "" }).run(
            sent.command,
            saving($.model, sent.turns),
          );
    },
    ClickedSuggestion: ($, { text }) => {
      const sent = sending($.model, readyOf($.model, $.queries.stored), $.props, text);
      return sent === undefined
        ? $.model
        : $.evolve({ turns: sent.turns, asking: true, error: "" }).run(
            sent.command,
            saving($.model, sent.turns),
          );
    },
    ClickedNewConversation: ($) =>
      $.model.asking || !readyOf($.model, $.queries.stored)
        ? $.model
        : $.evolve({ turns: [], error: "", draft: "" }).run(saving($.model, [])),
    ToggledField: ($, { id, key, kept }) =>
      $.evolve({
        turns: (turns) =>
          toChoice(turns, id, (choice) => ({
            ...choice,
            kept: kept
              ? choice.proposal.fields
                  .map((field) => field.key)
                  .filter((name) => name === key || choice.kept.includes(name))
              : choice.kept.filter((name) => name !== key),
          })),
      }),
    ClickedApply: ($, { id }) => {
      const choice = findChoice($.model.turns, id);
      return choice === undefined || choice.standing !== "open"
        ? $.model
        : $.evolve({
            turns: (turns) =>
              toChoice(turns, id, (open) => ({ ...open, standing: "applying", error: "" })),
          }).run(applying(choice));
    },
    ClickedDismiss: ($, { id }) => {
      const turns = toChoice($.model.turns, id, (choice) => ({ ...choice, standing: "dismissed" }));
      return $.evolve({ turns }).run(saving($.model, turns));
    },
    ReceivedText: ($, { text }) =>
      $.evolve({
        thinking: false,
        turns: (turns) => toAnswer(turns, (turn) => ({ ...turn, text: turn.text + text })),
      }),
    ReceivedReasoning: ($) => ($.model.thinking ? $.model : $.evolve({ thinking: true })),
    ReceivedCall: ($, call) =>
      $.evolve({
        thinking: false,
        turns: (turns) => toAnswer(turns, (turn) => ({ ...turn, calls: [...turn.calls, call] })),
      }),
    ReceivedProposal: ($, { proposal }) =>
      $.evolve({
        turns: (turns) =>
          toAnswer(turns, (turn) => ({ ...turn, choices: [...turn.choices, choiceOf(proposal)] })),
      }),
    EndedAnswer: ($) =>
      $.evolve({ asking: false, thinking: false }).run(saving($.model, $.model.turns)),
    FailedAnswer: ($, { reason }) => {
      const turns = quieted($.model.turns);
      return $.evolve({ asking: false, thinking: false, error: reason, turns }).run(
        saving($.model, turns),
      );
    },
    ClickedStop: ($) => {
      if (!$.model.asking) return $.model;
      const turns = quieted($.model.turns);
      return $.evolve({ asking: false, thinking: false, turns }).run(
        Command.interrupt(AskAssistant),
        saving($.model, turns),
      );
    },
    SucceededApply: ($, { id, written }) => {
      const turns = toChoice($.model.turns, id, (choice) => ({
        ...choice,
        standing: "applied",
        written,
      }));
      return $.evolve({ turns }).run(saving($.model, turns));
    },
    ChangedStoredConversation: ($) => {
      const stored = AsyncResult.getOrElse($.queries.stored, () => undefined);
      if (stored === undefined) return $.model;
      return $.model.asking || stored.revision === $.model.revision
        ? $.evolve({ read: true })
        : $.evolve({ turns: stored.turns, revision: stored.revision, read: true });
    },
    SucceededSaveConversation: ($, { revision }) => $.evolve({ revision }),
    FailedSaveConversation: ($, { reason }) => $.evolve({ error: `Not saved: ${reason}` }),
    FailedApply: ($, { id, reason }) =>
      $.evolve({
        turns: (turns) =>
          toChoice(turns, id, (choice) => ({ ...choice, standing: "open", error: reason })),
      }),
  },
  head: () => [Head.title("Assistant")],
  view,
});

export const AssistantPage = AssistantPageNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ReadCard.layer,
      AskAssistant.layer,
      ApplyChange.layer,
      ReadConversation.layer,
      SaveConversation.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
