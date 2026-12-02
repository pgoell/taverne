import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { ChevronDown, RotateCcw, Sparkles, X } from "lucide";
import type { Summary_Settings, Summary_Shown } from "../../../../api/generated.ts";
import { Taverne, withReason } from "../../../../api/Taverne.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { glass } from "../../../../components/ui/glass.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import { byOwner, Owner } from "../../../../queries/chats/Owner.ts";
import { ReadSummary } from "../../../../queries/extensions/summary/ReadSummary.ts";
import { ReadSummarySettings } from "../../../../queries/extensions/summary/ReadSummarySettings.ts";
import { ChatsTag, SettingsTag } from "../../../../queries/tags.ts";

const Setting = Schema.Union([Schema.String, Schema.Number, Schema.Boolean]);

const SummaryPanelMessage = UiSchema.TaggedEnum({
  UpdatedDraft: { text: Schema.String },
  ClickedSave: {},
  ClickedDiscard: {},
  ClickedSummarize: {},
  ClickedRestore: {},
  ClickedClose: {},
  ToggledMore: { open: Schema.Boolean },
  ChangedSetting: { key: Schema.String, value: Setting },
  SucceededSummarize: {},
  FailedSummarize: { reason: Schema.String },
  SucceededWriteSummary: {},
  FailedWriteSummary: { reason: Schema.String },
  SucceededRestoreSummary: {},
  FailedRestoreSummary: { reason: Schema.String },
  SucceededChangeSummarySettings: {},
  FailedChangeSummarySettings: { reason: Schema.String },
});
type SummaryPanelMessage = typeof SummaryPanelMessage.Type;

const SummaryPanelEvents = UiSchema.TaggedEnum({ RequestedClose: {} });

const Chat = { owner: Owner, chat: Schema.String };

class Summarize extends Command.Service<Summarize>()("chat/Summarize", {
  args: Chat,
  success: SummaryPanelMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat }) =>
        withReason(
          byOwner<Effect.Effect<unknown, unknown>>(owner, {
            card: (card) => taverne.summarize(card, chat, undefined),
            group: (group) => taverne.summarizeGroup(group, chat, undefined),
          }),
        ).pipe(
          Effect.match({
            onSuccess: () => SummaryPanelMessage.SucceededSummarize(),
            onFailure: (reason) => SummaryPanelMessage.FailedSummarize({ reason }),
          }),
        );
    }),
  );
}

class WriteSummary extends Command.Service<WriteSummary>()("chat/WriteSummary", {
  args: { ...Chat, revision: Schema.String, text: Schema.String },
  success: SummaryPanelMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, revision, text }) => {
        const payload = { revision, text };
        return withReason(
          byOwner<Effect.Effect<unknown, unknown>>(owner, {
            card: (card) => taverne.writeSummary(card, chat, { payload }),
            group: (group) => taverne.writeGroupSummary(group, chat, { payload }),
          }),
        ).pipe(
          Effect.match({
            onSuccess: () => SummaryPanelMessage.SucceededWriteSummary(),
            onFailure: (reason) => SummaryPanelMessage.FailedWriteSummary({ reason }),
          }),
        );
      };
    }),
  );
}

class RestoreSummary extends Command.Service<RestoreSummary>()("chat/RestoreSummary", {
  args: { ...Chat, revision: Schema.String },
  success: SummaryPanelMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, revision }) => {
        const params = { revision };
        return withReason(
          byOwner<Effect.Effect<unknown, unknown>>(owner, {
            card: (card) => taverne.restoreSummary(card, chat, { params }),
            group: (group) => taverne.restoreGroupSummary(group, chat, { params }),
          }),
        ).pipe(
          Effect.match({
            onSuccess: () => SummaryPanelMessage.SucceededRestoreSummary(),
            onFailure: (reason) => SummaryPanelMessage.FailedRestoreSummary({ reason }),
          }),
        );
      };
    }),
  );
}

class ChangeSummarySettings extends Command.Service<ChangeSummarySettings>()(
  "chat/ChangeSummarySettings",
  {
    args: { key: Schema.String, value: Setting },
    success: SummaryPanelMessage,
    invalidates: () => [SettingsTag, ChatsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ key, value }) =>
        withReason(taverne.changeSummarySettings({ payload: { [key]: value } })).pipe(
          Effect.match({
            onSuccess: () => SummaryPanelMessage.SucceededChangeSummarySettings(),
            onFailure: (reason) => SummaryPanelMessage.FailedChangeSummarySettings({ reason }),
          }),
        );
    }),
  );
}

const Working = Schema.Literals(["idle", "summarizing", "saving", "restoring"]);

const SummaryPanelModel = Schema.Struct({
  draft: Schema.NullOr(Schema.String),
  working: Working,
  error: Schema.String,
  more: Schema.Boolean,
});
type SummaryPanelModel = typeof SummaryPanelModel.Type;

const SummaryPanelDef = Html.component({
  name: "SummaryPanel",
  props: Schema.Struct(Chat),
  model: SummaryPanelModel,
  message: SummaryPanelMessage,
  events: SummaryPanelEvents,
  queries: {
    summary: {
      query: ReadSummary,
      args: ({ props }) => ({ owner: props.owner, chat: props.chat }),
    },
    settings: { query: ReadSummarySettings, args: () => ({}) },
  },
});

type H = Html.H<SummaryPanelMessage>;

const orUndefined = <A, E>(result: AsyncResult.AsyncResult<A, E>): A | undefined =>
  AsyncResult.getOrElse(result, () => undefined);

const field = cn(
  "w-full rounded-md border border-border bg-input px-3 text-sm outline-none placeholder:text-muted-foreground focus:border-primary/50",
);

const button = cn(
  "inline-flex h-9 items-center justify-center gap-2 rounded-md px-3 text-sm transition-colors disabled:opacity-40",
);
const primary = cn(button, "bg-primary font-semibold text-primary-foreground hover:bg-primary/90");
const quiet = cn(button, "text-muted-foreground hover:bg-accent hover:text-foreground");

const positions: ReadonlyArray<readonly [number, string]> = [
  [0, "Below the main prompt"],
  [2, "Above the main prompt"],
  [1, "In the chat, at a depth"],
  [-1, "Nowhere"],
];

const roles: ReadonlyArray<readonly [number, string]> = [
  [0, "System"],
  [1, "User"],
  [2, "Assistant"],
];

const numberOf = (settings: Summary_Settings, key: keyof Summary_Settings, fallback: number) => {
  const value = settings[key];
  return typeof value === "number" ? value : fallback;
};

const Section = (h: H, title: string) =>
  h.section
    .class(cn("flex flex-col gap-3 rounded-lg border border-border bg-black/15 p-3.5"))
    .children(
      h.h3
        .class(cn("text-xs font-semibold uppercase tracking-wide text-muted-foreground"))
        .children(title),
    );

const Labelled = (h: H, label: string, hint?: string) =>
  h.label
    .class(cn("flex flex-col gap-1.5"))
    .children(
      h.span.class(cn("text-sm font-medium")).children(label),
      hint !== undefined && h.span.class(cn("text-xs text-muted-foreground")).children(hint),
    );

const Toggle = (h: H, key: string, label: string, on: boolean, hint: string) =>
  h.label.class(cn("flex cursor-pointer items-start gap-3")).children(
    h.input
      .class(cn("mt-0.5 size-4 shrink-0 accent-(--primary)"))
      .attr("type", "checkbox")
      .checked(on)
      .on("change", ({ checked }) =>
        SummaryPanelMessage.ChangedSetting({
          key,
          value: key === "source" ? (checked ? "main" : "extras") : checked,
        }),
      ),
    h.span
      .class(cn("flex flex-col gap-0.5"))
      .children(
        h.span.class(cn("text-sm font-medium")).children(label),
        h.span.class(cn("text-xs text-muted-foreground")).children(hint),
      ),
  );

const NumberField = (
  h: H,
  key: keyof Summary_Settings,
  value: number,
  limits: { readonly min: number; readonly max: number; readonly step: number },
) =>
  h.input
    .class(cn(field, "h-9 tabular-nums"))
    .attrs({
      type: "number",
      inputmode: "numeric",
      min: String(limits.min),
      max: String(limits.max),
      step: String(limits.step),
    })
    .value(String(value))
    .on("change", ({ value }) =>
      SummaryPanelMessage.ChangedSetting({ key, value: Math.max(limits.min, Number(value) || 0) }),
    );

const Choice = (
  h: H,
  key: keyof Summary_Settings,
  value: number,
  options: ReadonlyArray<readonly [number, string]>,
) =>
  h.select
    .class(cn(field, "h-9"))
    .value(String(value))
    .on("change", ({ value }) => SummaryPanelMessage.ChangedSetting({ key, value: Number(value) }))
    .children(
      ...options.map(([number, label]) => h.option.attr("value", String(number)).children(label)),
    );

const Current = (h: H, model: SummaryPanelModel, shown: Summary_Shown | undefined) => {
  const held = shown?.summary ?? "";
  const text = model.draft ?? held;
  const busy = model.working !== "idle" || shown === undefined;
  const edited = model.draft !== null && model.draft !== held;
  return Section(h, "Story so far").children(
    h.textarea
      .class(cn(field, "min-h-44 resize-y py-2.5 font-serif text-[0.95rem] leading-7"))
      .attrs({
        rows: "8",
        placeholder: "No summary yet. One is written after enough messages, or summarize now.",
        "aria-label": "Summary",
      })
      .value(text)
      .on("input", ({ value }) => SummaryPanelMessage.UpdatedDraft({ text: value })),
    h.p
      .class(cn("text-xs text-muted-foreground"))
      .children(
        typeof shown?.index === "number"
          ? `Kept on message #${shown.index}. It goes into every reply after that.`
          : "Nothing goes into the prompt until there is a summary.",
      ),
    h.div.class(cn("flex flex-wrap gap-2")).children(
      edited
        ? [
            h.button
              .class(primary)
              .attr("type", "button")
              .disabled(busy)
              .on("click", SummaryPanelMessage.ClickedSave())
              .children(model.working === "saving" ? "Saving…" : "Save"),
            h.button
              .class(quiet)
              .attr("type", "button")
              .disabled(busy)
              .on("click", SummaryPanelMessage.ClickedDiscard())
              .children("Discard"),
          ]
        : [
            h.button
              .class(primary)
              .attr("type", "button")
              .disabled(busy)
              .on("click", SummaryPanelMessage.ClickedSummarize())
              .children(
                Icon(h, Sparkles, cn("size-4", model.working === "summarizing" && "animate-pulse")),
                model.working === "summarizing" ? "Summarizing…" : "Summarize now",
              ),
            h.button
              .class(quiet)
              .attrs({
                type: "button",
                title: "Take this summary back, so the one before it goes in again",
              })
              .disabled(busy || held === "")
              .on("click", SummaryPanelMessage.ClickedRestore())
              .children(Icon(h, RotateCcw, "size-4"), "Restore previous"),
          ],
    ),
  );
};

const Automatic = (h: H, settings: Summary_Settings) => {
  const on = settings.source === "main";
  return Section(h, "Automatic").children(
    Toggle(
      h,
      "source",
      "Summarize as the chat goes",
      on,
      "After a reply, the chat's own model updates the summary in the background.",
    ),
    on &&
      Toggle(
        h,
        "memoryFrozen",
        "Pause",
        settings.memoryFrozen === true,
        "Keep the summary as it is; it still goes into the prompt.",
      ),
    h.div.class(cn("grid grid-cols-2 items-end gap-3")).children(
      Labelled(h, "Every", "messages; 0 only on demand").children(
        NumberField(h, "promptInterval", numberOf(settings, "promptInterval", 10), {
          min: 0,
          max: 250,
          step: 1,
        }),
      ),
      Labelled(h, "Or after", "words; 0 never").children(
        NumberField(h, "promptForceWords", numberOf(settings, "promptForceWords", 0), {
          min: 0,
          max: 10000,
          step: 100,
        }),
      ),
      Labelled(h, "Length", "words to aim for").children(
        NumberField(h, "promptWords", numberOf(settings, "promptWords", 200), {
          min: 25,
          max: 1000,
          step: 25,
        }),
      ),
      Labelled(h, "Reply limit", "tokens; 0 the preset's").children(
        NumberField(h, "overrideResponseLength", numberOf(settings, "overrideResponseLength", 0), {
          min: 0,
          max: 4096,
          step: 16,
        }),
      ),
    ),
  );
};

const Placement = (h: H, settings: Summary_Settings, open: boolean) => {
  const position = numberOf(settings, "position", 0);
  return h.section.class(cn("rounded-lg border border-border bg-black/15")).children(
    h.button
      .class(cn("flex w-full items-center gap-2 px-3.5 py-3 text-left"))
      .attrs({ type: "button", "aria-expanded": open ? "true" : "false" })
      .on("click", SummaryPanelMessage.ToggledMore({ open: !open }))
      .children(
        h.span
          .class(cn("flex-1 text-xs font-semibold uppercase tracking-wide text-muted-foreground"))
          .children("Prompt and placement"),
        Icon(
          h,
          ChevronDown,
          cn("size-4 text-muted-foreground transition-transform", open && "rotate-180"),
        ),
      ),
    open &&
      h.div.class(cn("flex flex-col gap-3 border-t border-border p-3.5")).children(
        Labelled(h, "Instruction", "{{words}} stands for the length.").children(
          h.textarea
            .class(cn(field, "resize-y py-2 leading-6"))
            .attr("rows", "5")
            .value(settings.prompt ?? "")
            .on("change", ({ value }) =>
              SummaryPanelMessage.ChangedSetting({ key: "prompt", value }),
            ),
        ),
        Labelled(h, "Template", "{{summary}} stands for the summary.").children(
          h.input
            .class(cn(field, "h-9"))
            .value(settings.template ?? "")
            .on("change", ({ value }) =>
              SummaryPanelMessage.ChangedSetting({ key: "template", value }),
            ),
        ),
        Labelled(h, "Goes").children(Choice(h, "position", position, positions)),
        position === 1 &&
          h.div.class(cn("grid grid-cols-2 items-end gap-3")).children(
            Labelled(h, "Depth").children(
              NumberField(h, "depth", numberOf(settings, "depth", 2), {
                min: 0,
                max: 100,
                step: 1,
              }),
            ),
            Labelled(h, "As").children(Choice(h, "role", numberOf(settings, "role", 0), roles)),
          ),
        Toggle(
          h,
          "SkipWIAN",
          "Leave out lore at a depth",
          settings.SkipWIAN === true,
          "The summary request goes without world info entries placed in the chat.",
        ),
      ),
  );
};

const view = SummaryPanelDef.fragment((h, model: SummaryPanelModel) => {
  const shown = orUndefined(h.queries.summary);
  const settings = orUndefined(h.queries.settings);
  return h.aside
    .class(
      cn(
        glass,
        "fixed inset-2 z-20 flex flex-col overflow-hidden max-md:bg-background md:static md:inset-auto md:w-[24rem] md:shrink-0",
      ),
    )
    .attr("aria-label", "Summary")
    .children(
      h.header
        .class(cn("flex h-14 shrink-0 items-center gap-2 border-b border-border px-4"))
        .children(
          h.h2.class(cn("font-serif text-lg")).children("Summary"),
          h.span.class(cn("text-xs text-muted-foreground")).children("what the model remembers"),
          h.button
            .class(
              cn(
                "ml-auto flex size-8 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
              ),
            )
            .attrs({ type: "button", "aria-label": "Close summary" })
            .on("click", SummaryPanelMessage.ClickedClose())
            .children(Icon(h, X, "size-4")),
        ),
      h.div
        .class(cn("flex flex-1 flex-col gap-3 overflow-y-auto p-3 sm:p-4"))
        .children(
          model.error !== "" &&
            h.p
              .class(cn("rounded-md bg-destructive/15 px-3 py-2 text-sm text-destructive"))
              .attr("role", "alert")
              .children(model.error),
          AsyncResult.isFailure(h.queries.summary)
            ? h.p
                .class(cn("text-sm text-destructive"))
                .attr("role", "alert")
                .children("The summary could not be read.")
            : Current(h, model, shown),
          settings !== undefined && Automatic(h, settings),
          settings !== undefined && Placement(h, settings, model.more),
        ),
    );
});

const opened = ($: { readonly props: { readonly owner: Owner; readonly chat: string } }) => ({
  owner: $.props.owner,
  chat: $.props.chat,
});

const failed = (reason: string) => ({
  working: "idle" as const,
  error: reason,
});

/** The right column while summarising: the chat's running summary, and when and how it is made. */
export const SummaryPanelNoDeps = SummaryPanelDef.make({
  init: () => ({ draft: null, working: "idle", error: "", more: false }),
  update: {
    UpdatedDraft: ($, { text }) => $.evolve({ draft: text }),
    ClickedDiscard: ($) => $.evolve({ draft: null, error: "" }),
    ClickedSave: ($) => {
      const revision = orUndefined($.queries.summary)?.revision;
      return revision === undefined || $.model.draft === null || $.model.working !== "idle"
        ? $.model
        : $.evolve({ working: "saving", error: "" }).run(
            WriteSummary.make({ ...opened($), revision, text: $.model.draft }),
          );
    },
    ClickedSummarize: ($) =>
      $.model.working !== "idle"
        ? $.model
        : $.evolve({ working: "summarizing", error: "" }).run(Summarize.make(opened($))),
    ClickedRestore: ($) => {
      const revision = orUndefined($.queries.summary)?.revision;
      return revision === undefined || $.model.working !== "idle"
        ? $.model
        : $.evolve({ working: "restoring", error: "" }).run(
            RestoreSummary.make({ ...opened($), revision }),
          );
    },
    ClickedClose: ($) => $.emit(SummaryPanelEvents.RequestedClose()),
    ToggledMore: ($, { open }) => $.evolve({ more: open }),
    ChangedSetting: ($, { key, value }) =>
      $.evolve({ error: "" }).run(ChangeSummarySettings.make({ key, value })),
    SucceededSummarize: ($) => $.evolve({ working: "idle", draft: null }),
    FailedSummarize: ($, { reason }) => $.evolve(failed(reason)),
    SucceededWriteSummary: ($) => $.evolve({ working: "idle", draft: null }),
    FailedWriteSummary: ($, { reason }) => $.evolve(failed(reason)),
    SucceededRestoreSummary: ($) => $.evolve({ working: "idle", draft: null }),
    FailedRestoreSummary: ($, { reason }) => $.evolve(failed(reason)),
    SucceededChangeSummarySettings: ($) => $.model,
    FailedChangeSummarySettings: ($, { reason }) => $.evolve({ error: reason }),
  },
  view,
});

export const SummaryPanel = SummaryPanelNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ReadSummary.layer,
      ReadSummarySettings.layer,
      Summarize.layer,
      WriteSummary.layer,
      RestoreSummary.layer,
      ChangeSummarySettings.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
