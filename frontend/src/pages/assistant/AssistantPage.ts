import { Command, Component, Head, Router } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Check, CheckCheck, CircleAlert } from "lucide";
import { Taverne } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { pageSurface } from "../../components/ui/glass.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { saveButton } from "../../components/ui/Panel.ts";
import { ReadCard } from "../../queries/characters/ReadCard.ts";
import { ReadGroup } from "../../queries/characters/ReadGroup.ts";
import { ListModels } from "../../queries/settings/connection/ListModels.ts";
import { ReadConnection } from "../../queries/settings/connection/ReadConnection.ts";
import { AppRoute } from "../../routes.ts";
import { Prose, render } from "../chat/messages/prose/Prose.ts";
import { ScrollToEnd } from "../chat/messages/scroll/scroll.ts";
import {
  ApplyChange,
  AskAssistant,
  AssistantMessage,
  applying,
  ReadConversation,
  SaveConversation,
  type Stored,
} from "./actions.ts";
import { AssistantHeader, Composer, Empty } from "./chrome.ts";
import {
  answering,
  appliedKeysOf,
  type Call,
  choiceOf,
  effectiveAfter,
  findChoice,
  kept,
  linesOf,
  mergeRemoteTurns,
  remainingFieldsOf,
  type ScopeProps,
  said,
  scopeKeyOf,
  silent,
  type Turn,
  Turn as TurnSchema,
  toAnswer,
  toChoice,
  withKeptExistingItems,
  withResolved,
} from "./conversation.ts";
import { formatForEdit, parseEditedValue } from "./proposal/FieldView.ts";
import { ProposalCard, type ProposalViewState } from "./proposal/ProposalCard.ts";

const EditingField = Schema.Struct({
  id: Schema.String,
  key: Schema.String,
  text: Schema.String,
});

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
  /** Whether a save is under way, whose answer names the revision the next one goes over. */
  saving: Schema.Boolean,
  /** Whether `turns` changed since the save under way was sent. */
  unsaved: Schema.Boolean,
  /** Optional model override over the active chat connection's model. */
  modelOverride: Schema.NullOr(Schema.String),
  editing: Schema.NullOr(EditingField),
  finalViewKeys: Schema.Array(Schema.String),
  expandedFieldKeys: Schema.Array(Schema.String),
  expandedProposalIds: Schema.Array(Schema.String),
});
type AssistantModel = typeof AssistantModel.Type;

const AssistantDef = Html.component({
  name: "AssistantPage",
  props: Schema.Struct({
    card: Schema.NullOr(Schema.String),
    group: Schema.NullOr(Schema.String),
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
    group: {
      query: ReadGroup,
      args: ({ props }) => (props.group === null ? undefined : { group: props.group }),
    },
    stored: {
      query: ReadConversation,
      args: ({ props }) => ({ scope: scopeKeyOf(props) }),
      onChange: () => AssistantMessage.ChangedStoredConversation(),
    },
    models: {
      query: ListModels,
      args: () => ({}),
    },
    connection: {
      query: ReadConnection,
      args: () => ({}),
    },
  },
  restore: (model) => ({
    ...model,
    turns: kept(model.turns),
    asking: false,
    thinking: false,
    read: false,
    saving: false,
    unsaved: false,
    editing: null,
  }),
});

type H = Html.H<AssistantMessage>;

const CallChip = (h: H, call: Call) =>
  h.li
    .class(
      cn(
        "inline-flex max-w-full items-center gap-1.5 rounded-full border border-border bg-black/20 px-2.5 py-1 text-xs text-muted-foreground",
        call.error !== null && "border-destructive/40 text-destructive",
      ),
    )
    .attr("title", call.error ?? call.shown)
    .children(
      Icon(h, call.error === null ? Check : CircleAlert, "size-3.5 shrink-0"),
      h.span
        .class(cn("truncate"))
        .children(call.error === null ? call.shown : `${call.shown}: ${call.error}`),
    );

const Waiting = (h: H, thinking: boolean) =>
  h.p
    .class(cn("flex items-center gap-2 text-sm text-muted-foreground"))
    .attr("role", "status")
    .children(
      h.span.class(cn("size-2 animate-pulse rounded-full bg-primary")),
      thinking ? "Thinking…" : "Working…",
    );

const viewStateOf = (model: AssistantModel): ProposalViewState => ({
  editing: model.editing,
  finalViewKeys: model.finalViewKeys,
  expandedFieldKeys: model.expandedFieldKeys,
  expandedProposalIds: model.expandedProposalIds,
});

const TurnView = (h: H, turn: Turn, last: boolean, model: AssistantModel) => {
  if (turn.role === "user") {
    return h.div
      .class(
        cn(
          "ml-auto max-w-[85%] rounded-2xl rounded-br-sm bg-primary/20 px-4 py-2.5 text-sm leading-6 whitespace-pre-wrap break-words",
        ),
      )
      .children(turn.text);
  }
  const ui = viewStateOf(model);
  const openIds = turn.choices
    .filter((choice) => choice.standing === "open" && choice.kept.length > 0)
    .map((choice) => choice.proposal.id);
  return h.div.class(cn("flex min-w-0 flex-col gap-3")).children(
    turn.calls.length > 0 &&
      h.ul
        .class(cn("flex flex-wrap gap-1.5"))
        .attr("aria-label", "What the assistant looked at")
        .children(...turn.calls.map((call) => CallChip(h, call))),
    turn.text !== "" && Prose(h, render(turn.text, "blocked"), "min-w-0 text-sm leading-6"),
    openIds.length >= 2 &&
      h.div.class(cn("flex items-center justify-end")).children(
        h.button
          .class(cn(saveButton, "h-9 px-3 text-xs sm:h-8"))
          .attr("type", "button")
          .on("click", AssistantMessage.ClickedApplyAll({ ids: openIds }))
          .children(Icon(h, CheckCheck, "size-3.5"), `Apply all (${openIds.length})`),
      ),
    ...turn.choices.map((choice) => ProposalCard(h, choice, ui)),
    last && model.asking && Waiting(h, model.thinking),
  );
};

/**
 * Whether the page has seen the saved conversation, so that a save cannot
 * replace it unseen: read since the page started, or restored with the
 * revision the cached read holds.
 */
const readyOf = (model: AssistantModel, stored: AsyncResult.AsyncResult<Stored, string>) =>
  model.read ||
  (AsyncResult.isSuccess(stored) && !stored.waiting && stored.value.revision === model.revision);

const displayNameOf = (id: string | null, loaded: unknown): string | null =>
  id === null ? null : typeof loaded === "string" && loaded !== "" ? loaded : id;

const scrollSizeOf = (turns: ReadonlyArray<Turn>): number => {
  const last = turns[turns.length - 1];
  return turns.length * 1000 + (last?.text.length ?? 0) + (last?.choices.length ?? 0);
};

const view = AssistantDef.fragment((h, model: AssistantModel) => {
  const data = AsyncResult.getOrElse(h.queries.card, () => undefined);
  const groupData = AsyncResult.getOrElse(h.queries.group, () => undefined);
  const models = AsyncResult.getOrElse(h.queries.models, () => []);
  const connection = AsyncResult.getOrElse(h.queries.connection, () => undefined);
  const name = displayNameOf(h.props.card, data?.name);
  const groupName = displayNameOf(h.props.group, groupData?.name);
  const ready = readyOf(model, h.queries.stored);
  return h.main.class(cn(pageSurface, "flex min-w-0 flex-1 flex-col overflow-hidden")).children(
    AssistantHeader(h, {
      scope: h.props,
      name,
      groupName,
      modelOverride: model.modelOverride,
      defaultModel: connection?.model ?? null,
      models,
      hasTurns: model.turns.length > 0,
      asking: model.asking,
    }),
    h.div
      .class(cn("flex min-h-0 flex-1 flex-col overflow-y-auto"))
      .onMount(
        ScrollToEnd({
          size: scrollSizeOf(model.turns),
          first: 0,
          streaming: model.asking,
          replyKey: model.asking ? String(model.turns.length) : null,
        }),
      )
      .children(
        model.turns.length === 0
          ? Empty(h, name, groupName, h.props.chat, h.props.world, ready)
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
    Composer(h, model.draft, model.asking, ready),
  );
});

const sending = (model: AssistantModel, ready: boolean, scope: ScopeProps, text: string) => {
  if (!ready || model.asking || text.trim() === "") return undefined;
  const turns = [...model.turns, said(text.trim())];
  return {
    turns: [...turns, answering()],
    command: AskAssistant.make({
      messages: linesOf(turns),
      card: scope.card,
      group: scope.group,
      chat: scope.chat,
      world: scope.world,
      model: model.modelOverride,
    }),
  };
};

type Updating = Component.Update<AssistantModel, AssistantMessage, never, ScopeProps>;

/**
 * Takes `model` and saves its turns. While another save is under way they
 * wait for its answer, since a save over an outdated revision is refused.
 */
const saved = ($: Updating, model: AssistantModel) =>
  model.saving
    ? $.set({ ...model, unsaved: true })
    : $.set({ ...model, saving: true, unsaved: false }).run(
        SaveConversation.make({
          scope: scopeKeyOf($.props),
          turns: kept(model.turns),
          base: model.revision,
        }),
      );

const quieted = (turns: ReadonlyArray<Turn>) =>
  turns.filter((turn, at) => at < turns.length - 1 || !silent(turn));

const toggleList = (list: ReadonlyArray<string>, value: string): ReadonlyArray<string> =>
  list.includes(value) ? list.filter((item) => item !== value) : [...list, value];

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
    saving: false,
    unsaved: false,
    modelOverride: null,
    editing: null,
    finalViewKeys: [],
    expandedFieldKeys: [],
    expandedProposalIds: [],
  }),
  update: {
    UpdatedDraft: ($, { text }) => $.evolve({ draft: text }),
    PickedModel: ($, { model }) => $.evolve({ modelOverride: model }),
    ClearedScope: ($) =>
      $.run(Router.push(AppRoute, AppRoute.Assistant({ search: {} })).pipe(Command.asNoop)),
    RequestedSend: ($) => {
      const sent = sending($.model, readyOf($.model, $.queries.stored), $.props, $.model.draft);
      return sent === undefined
        ? $.model
        : saved($, {
            ...$.model,
            turns: sent.turns,
            draft: "",
            asking: true,
            error: "",
          }).run(sent.command);
    },
    ClickedSuggestion: ($, { text }) => {
      const sent = sending($.model, readyOf($.model, $.queries.stored), $.props, text);
      return sent === undefined
        ? $.model
        : saved($, { ...$.model, turns: sent.turns, asking: true, error: "" }).run(sent.command);
    },
    ClickedNewConversation: ($) =>
      $.model.asking || !readyOf($.model, $.queries.stored)
        ? $.model
        : saved($, { ...$.model, turns: [], error: "", draft: "", editing: null }),
    ToggledField: ($, { id, key, kept: keep }) =>
      $.evolve({
        turns: (turns) =>
          toChoice(turns, id, (choice) => ({
            ...choice,
            kept: keep
              ? choice.proposal.fields
                  .map((field) => field.key)
                  .filter(
                    (name) =>
                      !appliedKeysOf(choice).includes(name) &&
                      (name === key || choice.kept.includes(name)),
                  )
              : choice.kept.filter((name) => name !== key),
          })),
      }),
    StartedEditField: ($, { id, key }) => {
      const choice = findChoice($.model.turns, id);
      const field = choice?.proposal.fields.find((item) => item.key === key);
      if (choice === undefined || field === undefined) return $.model;
      return $.evolve({
        editing: { id, key, text: formatForEdit(effectiveAfter(choice, field)) },
      });
    },
    UpdatedEditDraft: ($, { text }) =>
      $.model.editing === null ? $.model : $.evolve({ editing: { ...$.model.editing, text } }),
    SavedEditField: ($) => {
      const editing = $.model.editing;
      if (editing === null) return $.model;
      const turns = toChoice($.model.turns, editing.id, (choice) => {
        const field = choice.proposal.fields.find((item) => item.key === editing.key);
        if (field === undefined) return choice;
        const nextValue = parseEditedValue(effectiveAfter(choice, field), editing.text);
        return {
          ...choice,
          edits: { ...choice.edits, [editing.key]: nextValue },
        };
      });
      return saved($, { ...$.model, turns, editing: null });
    },
    CancelledEditField: ($) => $.evolve({ editing: null }),
    KeptExistingListItems: ($, { id, key }) => {
      const turns = toChoice($.model.turns, id, (choice) => withKeptExistingItems(choice, key));
      return saved($, { ...$.model, turns });
    },
    ToggledDiffMode: ($, { id, key }) =>
      $.evolve({ finalViewKeys: (list) => toggleList(list, `${id}:${key}`) }),
    ToggledFieldExpand: ($, { id, key }) =>
      $.evolve({ expandedFieldKeys: (list) => toggleList(list, `${id}:${key}`) }),
    ToggledProposalExpand: ($, { id }) =>
      $.evolve({ expandedProposalIds: (list) => toggleList(list, id) }),
    ClickedApply: ($, { id }) => {
      const choice = findChoice($.model.turns, id);
      return choice === undefined || choice.standing !== "open" || choice.kept.length === 0
        ? $.model
        : $.evolve({
            editing: $.model.editing?.id === id ? null : $.model.editing,
            turns: (turns) =>
              toChoice(turns, id, (open) => ({ ...open, standing: "applying", error: "" })),
          }).run(applying(choice));
    },
    ClickedApplyAll: ($, { ids }) => {
      const open = ids
        .map((id) => findChoice($.model.turns, id))
        .filter(
          (choice): choice is NonNullable<typeof choice> =>
            choice !== undefined && choice.standing === "open" && choice.kept.length > 0,
        );
      if (open.length === 0) return $.model;
      const openSet = new Set(open.map((choice) => choice.proposal.id));
      return $.evolve({
        editing: null,
        turns: (turns) =>
          turns.map((turn) => ({
            ...turn,
            choices: turn.choices.map((choice) =>
              openSet.has(choice.proposal.id)
                ? { ...choice, standing: "applying" as const, error: "" }
                : choice,
            ),
          })),
      }).run(...open.map(applying));
    },
    ClickedDismiss: ($, { id }) => {
      const turns = toChoice($.model.turns, id, (choice) => ({ ...choice, standing: "dismissed" }));
      const editing = $.model.editing?.id === id ? null : $.model.editing;
      return saved($, { ...$.model, turns, editing });
    },
    ClickedReopen: ($, { id }) => {
      const turns = toChoice($.model.turns, id, (choice) => {
        if (choice.standing === "dismissed") {
          return { ...choice, standing: "open" as const, error: "" };
        }
        if (choice.standing === "applied") {
          const remaining = remainingFieldsOf(choice).map((field) => field.key);
          if (remaining.length === 0) return choice;
          return { ...choice, standing: "open" as const, kept: remaining, error: "" };
        }
        return choice;
      });
      return saved($, { ...$.model, turns });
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
    EndedAnswer: ($) => saved($, { ...$.model, asking: false, thinking: false }),
    FailedAnswer: ($, { reason }) => {
      const turns = quieted($.model.turns);
      return saved($, { ...$.model, asking: false, thinking: false, error: reason, turns });
    },
    ClickedStop: ($) => {
      if (!$.model.asking) return $.model;
      const turns = quieted($.model.turns);
      return saved($, { ...$.model, asking: false, thinking: false, turns }).run(
        Command.interrupt(AskAssistant),
      );
    },
    SucceededApply: ($, { id, written, appliedKeys }) => {
      const turns = toChoice($.model.turns, id, (choice) => {
        const allApplied = Array.from(new Set([...appliedKeysOf(choice), ...appliedKeys]));
        return {
          ...choice,
          standing: "applied",
          written,
          appliedKeys: allApplied,
        };
      });
      return saved($, { ...$.model, turns });
    },
    ChangedStoredConversation: ($) => {
      const stored = AsyncResult.getOrElse($.queries.stored, () => undefined);
      if (stored === undefined) return $.model;
      return $.model.asking || $.model.saving || stored.revision === $.model.revision
        ? $.evolve({ read: true })
        : $.evolve({
            turns: mergeRemoteTurns($.model.turns, stored.turns),
            revision: stored.revision,
            read: true,
          });
    },
    SucceededSaveConversation: ($, { revision, merged }) => {
      const turns = merged === null ? $.model.turns : withResolved($.model.turns, merged);
      const error = $.model.error.startsWith("Not saved: ") ? "" : $.model.error;
      const model = { ...$.model, turns, revision, error, saving: false };
      return model.unsaved ? saved($, model) : model;
    },
    FailedSaveConversation: ($, { reason }) => {
      const model = { ...$.model, error: `Not saved: ${reason}`, saving: false };
      return model.unsaved ? saved($, model) : model;
    },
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
      ReadGroup.layer,
      ListModels.layer,
      ReadConnection.layer,
      AskAssistant.layer,
      ApplyChange.layer,
      ReadConversation.layer,
      SaveConversation.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
