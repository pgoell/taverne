import { Component } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Plus, WandSparkles } from "lucide";
import type { Quick_replies_Shown, Quick_replies_Switched } from "../../../api/generated.ts";
import { Taverne } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { input, Note, Panel, quietButton, saveButton } from "../../../components/ui/Panel.ts";
import { Unsaved } from "../../../components/unsaved/Unsaved.ts";
import { ListQuickReplySets } from "../../../queries/extensions/quickReplies/ListSets.ts";
import { ReadQuickReplySet } from "../../../queries/extensions/quickReplies/ReadSet.ts";
import { ReadQuickReplySettings } from "../../../queries/extensions/quickReplies/ReadSettings.ts";
import { QuickReplySet, withReply } from "../../../queries/extensions/quickReplies/Set.ts";
import { assistantUrl } from "../../../routes.ts";
import {
  CreateSet,
  DeleteSet,
  PickGlobalSets,
  QuickRepliesMessage,
  RenameSet,
  SaveSet,
  SetSwitches,
} from "./actions.ts";
import { SetPicker } from "./Picker.ts";
import { SetEditor } from "./SetEditor.ts";
import {
  isTaken,
  movedReply,
  movedSet,
  shownSet,
  withContextChained,
  withContextLink,
  withoutContextLink,
  withoutReply,
  withoutSet,
  withReplyFlag,
  withReplyText,
  withSet,
} from "./sets.ts";

const QuickRepliesModel = Schema.Struct({
  open: Schema.NullOr(Schema.String),
  draft: Schema.NullOr(QuickReplySet),
  reply: Schema.NullOr(Schema.Number),
  creating: Schema.NullOr(Schema.String),
  renaming: Schema.NullOr(Schema.String),
  dirty: Schema.Boolean,
  confirmingDelete: Schema.Boolean,
  error: Schema.String,
});
type QuickRepliesModel = typeof QuickRepliesModel.Type;

const QuickRepliesDef = Html.component({
  name: "QuickReplies",
  model: QuickRepliesModel,
  message: QuickRepliesMessage,
  queries: {
    settings: { query: ReadQuickReplySettings, args: () => ({}) },
    names: { query: ListQuickReplySets, args: () => ({}) },
    set: {
      query: ReadQuickReplySet,
      args: ({ model }) => (model.open === null ? undefined : { name: model.open }),
      onChange: () => QuickRepliesMessage.LoadedSet(),
    },
  },
  restore: (model) => ({ ...model, renaming: null, creating: null }),
});

type State = {
  readonly queries: {
    readonly settings: AsyncResult.AsyncResult<
      {
        readonly sets: ReadonlyArray<Quick_replies_Shown>;
        readonly switches: Quick_replies_Switched;
      },
      unknown
    >;
    readonly names: AsyncResult.AsyncResult<{ readonly names: ReadonlyArray<string> }, unknown>;
  };
};

const noSets: ReadonlyArray<Quick_replies_Shown> = [];
const noNames: ReadonlyArray<string> = [];

const setupOf = ($: State) => AsyncResult.getOrElse($.queries.settings, () => undefined);
const namesOf = ($: State) =>
  AsyncResult.getOrElse($.queries.names, () => undefined)?.names ?? noNames;

type H = Html.H<QuickRepliesMessage>;

const Switch = (h: H, label: string, about: string, on: boolean, message: QuickRepliesMessage) =>
  h.label
    .class(cn("flex min-h-10 cursor-pointer items-start gap-3"))
    .children(
      h.input
        .class(cn("mt-0.5 size-4 shrink-0 accent-(--primary)"))
        .attr("type", "checkbox")
        .checked(on)
        .on("change", message),
      h.span
        .class(cn("flex flex-col"))
        .children(
          h.span.class(cn("text-sm")).children(label),
          h.span.class(cn("text-xs text-muted-foreground")).children(about),
        ),
    );

const SetList = (h: H, names: ReadonlyArray<string>, open: string | null) =>
  h.div.class(cn("flex flex-wrap gap-1.5")).children(
    ...names.map((name) =>
      h.button
        .class(
          cn(
            "inline-flex h-9 max-w-full items-center rounded-full border border-border px-3.5 text-sm transition-colors hover:bg-accent",
            name === open ? "bg-primary/15 text-primary" : "text-muted-foreground",
          ),
        )
        .attrs({ type: "button", "aria-pressed": name === open ? "true" : "false" })
        .on("click", QuickRepliesMessage.PickedSet({ name }))
        .children(h.span.class(cn("truncate")).children(name))
        .key(name),
    ),
  );

const view = QuickRepliesDef.fragment((h, model: QuickRepliesModel) => {
  const setup = setupOf(h);
  const names = namesOf(h);
  const switches = setup?.switches;
  return h.div.class(cn("flex flex-col gap-4")).children(
    Panel(h, "Quick Replies", "Buttons above the composer, and the scripts they run.").children(
      Note(h, model.error, "error"),
      Switch(
        h,
        "Quick Replies are on",
        "With this off the bar is hidden and no reply runs by itself.",
        switches?.is_enabled === true,
        QuickRepliesMessage.ToggledEnabled({ on: switches?.is_enabled !== true }),
      ),
      Switch(
        h,
        "One row of buttons",
        "Off, each set gets a row of its own.",
        switches?.is_combined === true,
        QuickRepliesMessage.ToggledCombined({ on: switches?.is_combined !== true }),
      ),
    ),
    Panel(h, "Sets every chat shows", "Drawn before the character's and the chat's own.").children(
      SetPicker(h, {
        list: setup?.sets ?? noSets,
        names,
        empty: "No set is shown in every chat.",
        picks: {
          add: (set) => QuickRepliesMessage.AddedSet({ set }),
          remove: (at) => QuickRepliesMessage.RemovedSet({ at }),
          move: (at, by) => QuickRepliesMessage.MovedSet({ at, by }),
          shown: (at, visible) => QuickRepliesMessage.ShownSet({ at, visible }),
        },
      }),
    ),
    Panel(h, "Sets", "Every set in the QuickReplies folder.").children(
      names.length === 0
        ? h.p.class(cn("text-sm text-muted-foreground")).children("No sets yet.")
        : SetList(h, names, model.open),
      model.creating === null
        ? h.button
            .class(cn(quietButton, "self-start"))
            .attr("type", "button")
            .on("click", QuickRepliesMessage.ClickedNewSet())
            .children(Icon(h, Plus, "size-4"), "New set")
        : h.form
            .class(cn("flex flex-wrap items-center gap-2"))
            .on("submit", QuickRepliesMessage.SubmittedNewSet())
            .children(
              h.input
                .class(cn(input, "min-w-40 flex-1"))
                .attrs({ "aria-label": "New set name", placeholder: "Name" })
                .value(model.creating)
                .on("input", ({ value }) => QuickRepliesMessage.UpdatedNewSet({ text: value }))
                .on("keydown", ({ key }) =>
                  key === "Escape" ? QuickRepliesMessage.ClickedNewSet() : undefined,
                ),
              h.button
                .class(saveButton)
                .attr("type", "submit")
                .disabled(model.creating.trim() === "")
                .children("Create"),
              h.button
                .class(quietButton)
                .attr("type", "button")
                .on("click", QuickRepliesMessage.ClickedNewSet())
                .children("Cancel"),
            ),
      h.div.class(cn("flex justify-end")).children(
        h.a
          .class(
            cn(
              "inline-flex h-9 items-center gap-1.5 rounded-md border border-border px-3 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:h-8 sm:px-2.5",
            ),
          )
          .attr("href", assistantUrl())
          .children(
            Icon(h, WandSparkles, "size-3.5 text-primary"),
            "Ask Assistant for quick replies",
          ),
      ),
      model.draft !== null &&
        SetEditor(h, {
          set: model.draft,
          names,
          open: model.reply,
          renaming: model.renaming,
          dirty: model.dirty,
          confirmingDelete: model.confirmingDelete,
        }),
    ),
    Unsaved(h, { props: { dirty: model.dirty } }),
  );
});

const edited =
  (change: (set: QuickReplySet) => QuickReplySet) =>
  (draft: QuickReplySet | null): QuickReplySet | null =>
    draft === null ? null : change(draft);

/** The settings tab for the quick reply bar, its set lists and its sets. */
export const QuickRepliesNoDeps = QuickRepliesDef.make({
  init: () => ({
    open: null,
    draft: null,
    reply: null,
    creating: null,
    renaming: null,
    dirty: false,
    confirmingDelete: false,
    error: "",
  }),
  update: {
    ToggledEnabled: ($, { on }) => {
      const switches = setupOf($)?.switches;
      return switches === undefined
        ? $.model
        : $.evolve({ error: "" }).run(
            SetSwitches.make({ switches: { ...switches, is_enabled: on } }),
          );
    },
    ToggledCombined: ($, { on }) => {
      const switches = setupOf($)?.switches;
      return switches === undefined
        ? $.model
        : $.evolve({ error: "" }).run(
            SetSwitches.make({ switches: { ...switches, is_combined: on } }),
          );
    },
    AddedSet: ($, { set }) =>
      $.evolve({ error: "" }).run(
        PickGlobalSets.make({ sets: withSet(setupOf($)?.sets ?? noSets, set) }),
      ),
    RemovedSet: ($, { at }) =>
      $.evolve({ error: "" }).run(
        PickGlobalSets.make({ sets: withoutSet(setupOf($)?.sets ?? noSets, at) }),
      ),
    MovedSet: ($, { at, by }) =>
      $.evolve({ error: "" }).run(
        PickGlobalSets.make({ sets: movedSet(setupOf($)?.sets ?? noSets, at, by) }),
      ),
    ShownSet: ($, { at, visible }) =>
      $.evolve({ error: "" }).run(
        PickGlobalSets.make({ sets: shownSet(setupOf($)?.sets ?? noSets, at, visible) }),
      ),
    PickedSet: ($, { name }) =>
      $.evolve({
        open: (was) => (was === name ? null : name),
        draft: null,
        reply: null,
        renaming: null,
        dirty: false,
        confirmingDelete: false,
        error: "",
      }),
    LoadedSet: ($) => {
      const read = AsyncResult.getOrElse($.queries.set, () => undefined);
      return read === undefined || $.model.draft !== null
        ? $.model
        : $.evolve({ draft: read, dirty: false });
    },
    ClosedSet: ($) =>
      $.evolve({
        open: null,
        draft: null,
        reply: null,
        renaming: null,
        dirty: false,
        confirmingDelete: false,
      }),
    ClickedNewSet: ($) => $.evolve({ creating: (was) => (was === null ? "" : null) }),
    UpdatedNewSet: ($, { text }) => $.evolve({ creating: text }),
    SubmittedNewSet: ($) => {
      const name = $.model.creating?.trim() ?? "";
      if (name === "") return $.model;
      if (isTaken(namesOf($), name)) {
        return $.evolve({ error: `A set called “${name}” is already there.` });
      }
      return $.evolve({ creating: null, open: name, draft: null, reply: null, error: "" }).run(
        CreateSet.make({ name }),
      );
    },
    ClickedRenameSet: ($) => $.evolve({ renaming: $.model.open }),
    UpdatedRenameSet: ($, { text }) => $.evolve({ renaming: text }),
    SubmittedRenameSet: ($) => {
      const name = $.model.open;
      const to = $.model.renaming?.trim() ?? "";
      if (name === null || to === "" || to === name) return $.evolve({ renaming: null });
      return $.evolve({ renaming: null, open: to, draft: null, error: "" }).run(
        RenameSet.make({ name, to }),
      );
    },
    CancelledRenameSet: ($) => $.evolve({ renaming: null }),
    ClickedDeleteSet: ($) => {
      const name = $.model.open;
      if (name !== null && !$.model.confirmingDelete) return $.evolve({ confirmingDelete: true });
      return name === null
        ? $.model
        : $.evolve({
            open: null,
            draft: null,
            reply: null,
            renaming: null,
            confirmingDelete: false,
            error: "",
          }).run(DeleteSet.make({ name }));
    },
    ToggledSetFlag: ($, { field, on }) =>
      $.evolve({ draft: edited((set) => ({ ...set, [field]: on })), dirty: true }),
    UpdatedColor: ($, { text }) =>
      $.evolve({ draft: edited((set) => ({ ...set, color: text })), dirty: true }),
    ClickedAddReply: ($) =>
      $.evolve({
        draft: edited((set) => withReply(set, "")),
        reply: $.model.draft?.replies.length ?? null,
        dirty: true,
      }),
    RemovedReply: ($, { at }) =>
      $.evolve({ draft: edited((set) => withoutReply(set, at)), reply: null, dirty: true }),
    MovedReply: ($, { at, by }) =>
      $.evolve({ draft: edited((set) => movedReply(set, at, by)), reply: null, dirty: true }),
    UpdatedReplyText: ($, { at, field, text }) =>
      $.evolve({ draft: edited((set) => withReplyText(set, at, field, text)), dirty: true }),
    ToggledReplyFlag: ($, { at, field, on }) =>
      $.evolve({ draft: edited((set) => withReplyFlag(set, at, field, on)), dirty: true }),
    ToggledReplyOpen: ($, { at }) => $.evolve({ reply: (was) => (was === at ? null : at) }),
    AddedContextLink: ($, { at, set }) =>
      $.evolve({ draft: edited((one) => withContextLink(one, at, set)), dirty: true }),
    RemovedContextLink: ($, { at, which }) =>
      $.evolve({ draft: edited((set) => withoutContextLink(set, at, which)), dirty: true }),
    ToggledContextChained: ($, { at, which, chained }) =>
      $.evolve({
        draft: edited((set) => withContextChained(set, at, which, chained)),
        dirty: true,
      }),
    SubmittedSet: ($) => {
      const draft = $.model.draft;
      return draft === null
        ? $.model
        : $.evolve({ dirty: false, error: "" }).run(SaveSet.make({ set: draft }));
    },
    SucceededChange: ($) => $.evolve({ error: "" }),
    FailedChange: ($, { reason }) => $.evolve({ error: reason }),
  },
  view,
});

export const QuickReplies = QuickRepliesNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ReadQuickReplySettings.layer,
      ListQuickReplySets.layer,
      ReadQuickReplySet.layer,
      SetSwitches.layer,
      PickGlobalSets.layer,
      SaveSet.layer,
      CreateSet.layer,
      DeleteSet.layer,
      RenameSet.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
