import { Command, Component, Subscription, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema, Stream } from "effect";
import { RotateCcw, Sparkles, Square, Tags, X } from "lucide";
import {
  Discover_ApplyMode,
  type Discover_JobStatus,
  type Discover_Status,
  Discover_JobStatus as DiscoverJobStatusSchema,
  Discover_Status as DiscoverStatusSchema,
} from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { CharactersTag } from "../../../queries/tags.ts";

const applyModes: ReadonlyArray<{ readonly id: Discover_ApplyMode; readonly label: string }> = [
  { id: "recommender_only", label: "Recommender only" },
  { id: "merge_card_tags", label: "Merge card tags" },
  { id: "replace_card_tags", label: "Replace card tags" },
];

const TuningMessage = UiSchema.TaggedEnum({
  SucceededLoadStatus: { info: DiscoverStatusSchema },
  FailedLoadStatus: { reason: Schema.String },
  TickedStatusPoll: {},
  UpdatedEmbedModel: { value: Schema.String },
  UpdatedRetagModel: { value: Schema.String },
  PickedApplyMode: { mode: Discover_ApplyMode },
  ToggledOnlyMissing: {},
  ClickedStartEmbed: { force: Schema.Boolean },
  ClickedStartRetag: {},
  ClickedCancelJob: {},
  ClickedResetSwipes: {},
  ClickedClose: {},
  SucceededJobAction: { job: DiscoverJobStatusSchema, notice: Schema.String },
  SucceededResetSwipes: { cleared: Schema.Number },
  FailedAction: { reason: Schema.String },
});
type TuningMessage = typeof TuningMessage.Type;

const TuningEvent = UiSchema.TaggedEnum({
  Closed: {},
  FinishedJob: { notice: Schema.String },
  ResetSwipes: { cleared: Schema.Number },
});

const TuningModel = Schema.Struct({
  statusInfo: Schema.NullOr(DiscoverStatusSchema),
  loading: Schema.Boolean,
  embedModel: Schema.String,
  embedModelEdited: Schema.Boolean,
  retagModel: Schema.String,
  applyMode: Discover_ApplyMode,
  onlyMissing: Schema.Boolean,
  notice: Schema.String,
  error: Schema.String,
});
type TuningModel = typeof TuningModel.Type;

class LoadStatus extends Command.Service<LoadStatus>()("discover/LoadStatus", {
  args: {},
  success: TuningMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () =>
        withReason(taverne.discoverStatus({})).pipe(
          Effect.match({
            onSuccess: (info) => TuningMessage.SucceededLoadStatus({ info }),
            onFailure: (reason) => TuningMessage.FailedLoadStatus({ reason }),
          }),
        );
    }),
  );
}

class StartEmbed extends Command.Service<StartEmbed>()("discover/StartEmbed", {
  args: { model: Schema.String, force: Schema.Boolean },
  success: TuningMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ model, force }) =>
        withReason(
          taverne.startDiscoverEmbed({
            payload: { model: model.trim(), force },
          }),
        ).pipe(
          Effect.match({
            onSuccess: (job) =>
              TuningMessage.SucceededJobAction({ job, notice: `Embedding ${job.total} cards…` }),
            onFailure: (reason) => TuningMessage.FailedAction({ reason }),
          }),
        );
    }),
  );
}

class StartRetag extends Command.Service<StartRetag>()("discover/StartRetag", {
  args: {
    model: Schema.String,
    applyMode: Discover_ApplyMode,
    onlyMissing: Schema.Boolean,
  },
  success: TuningMessage,
  invalidates: () => [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ model, applyMode, onlyMissing }) =>
        withReason(
          taverne.startDiscoverRetag({
            payload: {
              model: model.trim() === "" ? null : model.trim(),
              apply_mode: applyMode,
              only_missing: onlyMissing,
            },
          }),
        ).pipe(
          Effect.match({
            onSuccess: (job) =>
              TuningMessage.SucceededJobAction({
                job,
                notice: `Retagging ${job.total} cards with ${job.model}…`,
              }),
            onFailure: (reason) => TuningMessage.FailedAction({ reason }),
          }),
        );
    }),
  );
}

class CancelJob extends Command.Service<CancelJob>()("discover/CancelJob", {
  args: {},
  success: TuningMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () =>
        withReason(taverne.cancelDiscoverJob({})).pipe(
          Effect.match({
            onSuccess: (job) =>
              TuningMessage.SucceededJobAction({ job, notice: "Cancelling job…" }),
            onFailure: (reason) => TuningMessage.FailedAction({ reason }),
          }),
        );
    }),
  );
}

class ResetSwipes extends Command.Service<ResetSwipes>()("discover/ResetSwipes", {
  args: {},
  success: TuningMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () =>
        withReason(taverne.resetDiscoverEvents({})).pipe(
          Effect.match({
            onSuccess: (res) => TuningMessage.SucceededResetSwipes({ cleared: res.cleared }),
            onFailure: (reason) => TuningMessage.FailedAction({ reason }),
          }),
        );
    }),
  );
}

export const formatUsd = (amount: number): string => {
  if (amount <= 0) return "$0.00";
  if (amount < 0.01) return "<$0.01";
  return `$${amount.toFixed(2)}`;
};

const TuningDef = Html.component({
  name: "DiscoverTuningPanel",
  model: TuningModel,
  message: TuningMessage,
  events: TuningEvent,
});

const pct = (done: number, total: number): number =>
  total <= 0 ? 0 : Math.min(100, Math.round((done / total) * 100));

const jobHeadline = (job: Discover_JobStatus): string => {
  if (job.running) {
    const label = job.kind === "embed" ? "Embedding" : "Retagging";
    return `${label} (${job.model}): ${job.done} / ${job.total}`;
  }
  if (job.cancelled) return `Cancelled (${job.done} / ${job.total} done)`;
  const failSuffix = job.failed > 0 ? `, ${job.failed} failed` : "";
  return `Last ${job.kind ?? "job"}: ${job.done} / ${job.total} done${failSuffix}`;
};

const JobBanner = (h: Html.H<TuningMessage>, job: Discover_JobStatus) => {
  if (!job.running && job.total === 0 && !job.last_error) return false;
  const progress = pct(job.done + job.failed, job.total);
  return h.div
    .class(cn("flex flex-col gap-1.5 rounded-xl border border-border bg-muted/40 p-2.5"))
    .children(
      h.div.class(cn("flex items-center justify-between gap-2")).children(
        h.span.class(cn("font-medium text-foreground")).children(jobHeadline(job)),
        job.running &&
          h.button
            .class(
              cn(
                "inline-flex items-center gap-1 rounded-md border border-destructive/40 bg-destructive/15 px-2 py-0.5 text-[11px] font-medium text-destructive transition-colors hover:bg-destructive/25",
              ),
            )
            .attrs({ type: "button" })
            .on("click", TuningMessage.ClickedCancelJob())
            .children(Icon(h, Square, "size-3"), "Cancel"),
      ),
      job.total > 0 &&
        h.div
          .class(cn("h-1.5 w-full overflow-hidden rounded-full bg-muted"))
          .children(
            h.div
              .class(cn("h-full bg-primary transition-all duration-200"))
              .style({ width: `${progress}%` }),
          ),
      job.last_error && h.p.class(cn("text-[11px] text-destructive")).children(job.last_error),
    );
};

const tuningCard = cn("flex flex-col gap-2 rounded-xl border border-border bg-muted/25 p-3");
const tuningInput = cn(
  "h-10 rounded-md border border-border bg-background px-2.5 text-base text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-primary sm:h-8 sm:px-2 sm:text-xs",
);
const tuningBtn = cn(
  "inline-flex h-9 items-center gap-1 rounded-md px-3 transition-colors disabled:opacity-45 sm:h-7 sm:px-2.5",
);
const tuningPrimary = cn(
  tuningBtn,
  "bg-primary font-medium text-primary-foreground hover:bg-primary/90",
);

const EmbedSection = (h: Html.H<TuningMessage>, info: Discover_Status, model: TuningModel) => {
  const pending = info.estimate.embed_pending_cards;
  const costLabel =
    pending === 0
      ? "Up to date"
      : `~${formatUsd(info.estimate.embed_estimated_usd)} (${pending} pending)`;
  return h.div.class(tuningCard).children(
    h.div
      .class(cn("flex items-center justify-between font-medium text-foreground"))
      .children(
        h.span.children("Semantic Embeddings"),
        h.span.class(cn("text-[11px] text-muted-foreground")).children(costLabel),
      ),
    h.input
      .class(tuningInput)
      .attrs({
        type: "text",
        value: model.embedModel,
        placeholder: info.embed_model,
        "aria-label": "Embedding model",
      })
      .on("input", (event) => TuningMessage.UpdatedEmbedModel({ value: event.value })),
    h.div.class(cn("flex flex-wrap gap-1.5")).children(
      h.button
        .class(tuningPrimary)
        .attrs({ type: "button" })
        .disabled(info.job.running || pending === 0)
        .on("click", TuningMessage.ClickedStartEmbed({ force: false }))
        .children(Icon(h, Sparkles, "size-3.5"), "Embed pending"),
      h.button
        .class(cn(tuningBtn, "border border-border bg-muted text-foreground hover:bg-accent"))
        .attrs({ type: "button" })
        .disabled(info.job.running || info.total_cards === 0)
        .on("click", TuningMessage.ClickedStartEmbed({ force: true }))
        .children("Re-embed all"),
    ),
  );
};

const RetagSection = (h: Html.H<TuningMessage>, info: Discover_Status, model: TuningModel) => {
  const costLabel = model.onlyMissing
    ? `~${formatUsd(info.estimate.retag_estimated_usd)} (${info.estimate.retag_pending_cards} pending)`
    : `~${formatUsd(info.estimate.retag_all_estimated_usd)} (all ${info.total_cards})`;
  const emptyTarget = model.onlyMissing
    ? info.estimate.retag_pending_cards === 0
    : info.total_cards === 0;
  return h.div.class(tuningCard).children(
    h.div
      .class(cn("flex items-center justify-between font-medium text-foreground"))
      .children(
        h.span.children("AI Retagging"),
        h.span.class(cn("text-[11px] text-muted-foreground")).children(costLabel),
      ),
    h.input
      .class(tuningInput)
      .attrs({
        type: "text",
        value: model.retagModel,
        placeholder: info.retag_model,
        "aria-label": "Retagging model",
      })
      .on("input", (event) => TuningMessage.UpdatedRetagModel({ value: event.value })),
    h.div.class(cn("flex flex-wrap gap-1.5")).children(
      ...applyModes.map((mode) =>
        h.button
          .class(
            cn(
              "min-h-8 rounded-full bg-muted px-2.5 py-1 text-[11px] text-muted-foreground transition-colors hover:text-foreground sm:min-h-0 sm:px-2 sm:py-0.5",
              model.applyMode === mode.id && "bg-primary/20 text-foreground",
            ),
          )
          .attrs({ type: "button", "aria-pressed": String(model.applyMode === mode.id) })
          .on("click", TuningMessage.PickedApplyMode({ mode: mode.id }))
          .children(mode.label),
      ),
    ),
    h.div.class(cn("flex flex-wrap items-center justify-between gap-2")).children(
      h.label
        .class(
          cn(
            "inline-flex min-h-9 cursor-pointer items-center gap-2 text-muted-foreground sm:min-h-0",
          ),
        )
        .children(
          h.input
            .class(cn("size-4 accent-(--primary)"))
            .attrs({ type: "checkbox" })
            .checked(model.onlyMissing)
            .on("change", TuningMessage.ToggledOnlyMissing()),
          "Skip already tagged",
        ),
      h.button
        .class(tuningPrimary)
        .attrs({ type: "button" })
        .disabled(info.job.running || emptyTarget)
        .on("click", TuningMessage.ClickedStartRetag())
        .children(Icon(h, Tags, "size-3.5"), "Run retag"),
    ),
  );
};

const StatTile = (h: Html.H<TuningMessage>, label: string, value: string) =>
  h.div
    .class(cn("rounded-xl border border-border bg-muted/30 px-2.5 py-2"))
    .children(
      h.div.class(cn("text-[10px] tracking-wider text-muted-foreground uppercase")).children(label),
      h.div.class(cn("mt-0.5 text-sm font-semibold text-foreground")).children(value),
    );

const view = TuningDef.fragment((h, model: TuningModel) => {
  const info = model.statusInfo;
  return h.div.class(cn("contents")).children(
    h.div
      .class(cn("fixed inset-0 z-40 bg-black/55 backdrop-blur-xs"))
      .on("click", TuningMessage.ClickedClose())
      .children(),
    h.section
      .class(
        cn(
          "fixed inset-x-0 bottom-0 z-50 flex max-h-[85dvh] flex-col gap-3 overflow-y-auto rounded-t-2xl border-t border-border bg-popover p-4 pb-[max(1rem,env(safe-area-inset-bottom))] text-xs shadow-2xl backdrop-blur-xl sm:inset-auto sm:top-1/2 sm:left-1/2 sm:w-[min(92vw,42rem)] sm:-translate-x-1/2 sm:-translate-y-1/2 sm:rounded-2xl sm:border sm:pb-4",
        ),
      )
      .attrs({ role: "dialog", "aria-label": "Recommender and AI retagging" })
      .children(
        h.div.class(cn("flex items-center justify-between gap-2")).children(
          h.div
            .class(cn("flex items-center gap-2 font-semibold text-foreground"))
            .children(Icon(h, Sparkles, "size-4 text-primary"), "Recommender & AI Retagging"),
          h.button
            .class(
              cn(
                "inline-flex size-9 items-center justify-center rounded-full text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-7",
              ),
            )
            .attrs({ type: "button", "aria-label": "Close recommender panel" })
            .on("click", TuningMessage.ClickedClose())
            .children(Icon(h, X, "size-4")),
        ),
        model.notice !== "" && h.p.class(cn("text-primary")).children(model.notice),
        model.error !== "" && h.p.class(cn("text-destructive")).children(model.error),
        info === null
          ? h.p
              .class(cn("text-muted-foreground"))
              .children(model.loading ? "Loading library stats…" : "Status unavailable.")
          : h.div.class(cn("flex flex-col gap-3")).children(
              h.div
                .class(cn("grid grid-cols-3 gap-2 tabular-nums"))
                .children(
                  StatTile(h, "Embedded", `${info.embedded_cards} / ${info.total_cards}`),
                  StatTile(h, "AI Tagged", `${info.ai_tagged_cards} / ${info.total_cards}`),
                  StatTile(h, "Swipes", String(info.event_count)),
                ),
              JobBanner(h, info.job),
              h.div
                .class(cn("grid gap-3 sm:grid-cols-2"))
                .children(EmbedSection(h, info, model), RetagSection(h, info, model)),
              h.div
                .class(
                  cn(
                    "flex flex-wrap items-center justify-between gap-2 border-t border-border pt-2.5 text-[11px]",
                  ),
                )
                .children(
                  h.span
                    .class(cn("min-w-0 flex-1 text-muted-foreground"))
                    .children("Uses OpenRouter key in secrets.json; progress resumes across runs."),
                  h.button
                    .class(
                      cn(
                        tuningBtn,
                        "border border-border bg-muted px-2.5 text-muted-foreground hover:bg-accent hover:text-foreground sm:px-2",
                      ),
                    )
                    .attrs({ type: "button" })
                    .disabled(info.event_count === 0)
                    .on("click", TuningMessage.ClickedResetSwipes())
                    .children(Icon(h, RotateCcw, "size-3"), "Reset swipes"),
                ),
            ),
      ),
  );
});

const TuningPanelNoDeps = TuningDef.make({
  init: ($) =>
    $.set({
      statusInfo: null as Discover_Status | null,
      loading: true,
      embedModel: "",
      embedModelEdited: false,
      retagModel: "",
      applyMode: "recommender_only" as Discover_ApplyMode,
      onlyMissing: true,
      notice: "",
      error: "",
    }).run(LoadStatus.make({})),
  subscriptions: ($) =>
    $.model.statusInfo?.job.running === true
      ? [
          Subscription.make("discover-job-poll", "running", () =>
            Stream.tick("1500 millis").pipe(Stream.map(() => TuningMessage.TickedStatusPoll())),
          ),
        ]
      : [],
  update: ($, message) =>
    TuningMessage.match(message, {
      SucceededLoadStatus: ({ info }) => {
        const wasRunning = $.model.statusInfo?.job.running === true;
        const justFinished = wasRunning && !info.job.running;
        const finishedNotice = info.job.cancelled
          ? "Job cancelled."
          : `Finished ${info.job.kind ?? "job"}: ${info.job.done} updated.`;
        const next = $.evolve({
          statusInfo: info,
          loading: false,
          embedModel: (prev) => ($.model.embedModelEdited ? prev : info.embed_model),
          retagModel: (prev) => (prev === "" ? info.retag_model : prev),
          notice: (prev) => (justFinished ? finishedNotice : prev),
        });
        return justFinished ? next.emit(TuningEvent.FinishedJob({ notice: finishedNotice })) : next;
      },
      FailedLoadStatus: ({ reason }) => $.evolve({ loading: false, error: reason }),
      TickedStatusPoll: () => $.run(LoadStatus.make({})),
      UpdatedEmbedModel: ({ value }) => $.evolve({ embedModel: value, embedModelEdited: true }),
      UpdatedRetagModel: ({ value }) => $.evolve({ retagModel: value }),
      PickedApplyMode: ({ mode }) => $.evolve({ applyMode: mode }),
      ToggledOnlyMissing: () => $.evolve({ onlyMissing: (v) => !v }),
      ClickedStartEmbed: ({ force }) =>
        $.evolve({ error: "", notice: "", embedModelEdited: false }).run(
          StartEmbed.make({ model: $.model.embedModel, force }),
        ),
      ClickedStartRetag: () =>
        $.evolve({ error: "", notice: "" }).run(
          StartRetag.make({
            model: $.model.retagModel,
            applyMode: $.model.applyMode,
            onlyMissing: $.model.onlyMissing,
          }),
        ),
      ClickedCancelJob: () => $.evolve({ error: "" }).run(CancelJob.make({})),
      ClickedResetSwipes: () => $.evolve({ error: "" }).run(ResetSwipes.make({})),
      ClickedClose: () => $.emit(TuningEvent.Closed()),
      SucceededJobAction: ({ job, notice }) =>
        $.evolve({
          notice,
          error: "",
          statusInfo: (info) => (info === null ? null : { ...info, job }),
        }).run(LoadStatus.make({})),
      SucceededResetSwipes: ({ cleared }) =>
        $.evolve({ notice: `Cleared ${cleared} saved swipe events.`, error: "" })
          .run(LoadStatus.make({}))
          .emit(TuningEvent.ResetSwipes({ cleared })),
      FailedAction: ({ reason }) => $.evolve({ error: reason }),
    }),
  view,
});

/** Self-contained panel for Discover embeddings, GLM-5.2 retagging, and swipe reset. */
export const TuningPanel = TuningPanelNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      LoadStatus.layer,
      StartEmbed.layer,
      StartRetag.layer,
      CancelJob.layer,
      ResetSwipes.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
