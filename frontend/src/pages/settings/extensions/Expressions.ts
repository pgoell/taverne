import { Command, Component, UiSchema, type View } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { input, Note, Panel, quietButton, saveButton } from "../../../components/ui/Panel.ts";
import { SettingsTag } from "../../../queries/tags.ts";
import {
  type ExpressionSettings,
  LLM,
  NONE,
  ReadExpressionSettings,
} from "../../chat/extensions/expressions/settings.ts";

const ExpressionsMessage = UiSchema.TaggedEnum({
  ToggledClassifier: { on: Schema.Boolean },
  ToggledAvailableOnly: { on: Schema.Boolean },
  ToggledAlternates: { on: Schema.Boolean },
  UpdatedPrompt: { text: Schema.String },
  UpdatedFallback: { text: Schema.String },
  UpdatedLabels: { text: Schema.String },
  ClickedDiscard: {},
  ClickedSave: {},
  SucceededSave: {},
  FailedSave: { reason: Schema.String },
});
type ExpressionsMessage = typeof ExpressionsMessage.Type;

/** What the user typed, each key null until they change it. */
const Draft = Schema.Struct({
  api: Schema.NullOr(Schema.Int),
  prompt: Schema.NullOr(Schema.String),
  fallback: Schema.NullOr(Schema.String),
  labels: Schema.NullOr(Schema.String),
  availableOnly: Schema.NullOr(Schema.Boolean),
  alternates: Schema.NullOr(Schema.Boolean),
});
type Draft = typeof Draft.Type;

const empty: Draft = {
  api: null,
  prompt: null,
  fallback: null,
  labels: null,
  availableOnly: null,
  alternates: null,
};

const ExpressionsModel = Schema.Struct({
  draft: Draft,
  status: Schema.String,
  error: Schema.String,
});
type ExpressionsModel = typeof ExpressionsModel.Type;

class SaveExpressions extends Command.Service<SaveExpressions>()("settings/SaveExpressions", {
  args: {
    api: Schema.Int,
    prompt: Schema.String,
    fallback: Schema.String,
    labels: Schema.Array(Schema.String),
    availableOnly: Schema.Boolean,
    alternates: Schema.Boolean,
  },
  success: ExpressionsMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ api, prompt, fallback, labels, availableOnly, alternates }) =>
        withReason(
          taverne.changeExpressionSettings({
            payload: {
              api,
              llmPrompt: prompt,
              fallback_expression: fallback,
              custom: labels,
              filterAvailable: availableOnly,
              allowMultiple: alternates,
            },
          }),
        ).pipe(
          Effect.match({
            onSuccess: () => ExpressionsMessage.SucceededSave(),
            onFailure: (reason) => ExpressionsMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

const ExpressionsDef = Html.component({
  name: "Expressions",
  model: ExpressionsModel,
  message: ExpressionsMessage,
  queries: { settings: { query: ReadExpressionSettings, args: () => ({}) } },
});

type H = Html.H<ExpressionsMessage>;

/** What the controls show: what the user typed, else what the file holds. */
const shown = (settings: ExpressionSettings | undefined, draft: Draft) => ({
  api: draft.api ?? settings?.api ?? NONE,
  prompt: draft.prompt ?? settings?.llmPrompt ?? "",
  fallback: draft.fallback ?? settings?.fallback_expression ?? "",
  labels: draft.labels ?? (settings?.custom ?? []).join(", "),
  availableOnly: draft.availableOnly ?? settings?.filterAvailable ?? false,
  alternates: draft.alternates ?? settings?.allowMultiple ?? true,
});

const labelsOf = (text: string) =>
  text
    .split(",")
    .map((label) => label.trim().toLowerCase())
    .filter((label) => label !== "");

const Toggle = (
  h: H,
  label: string,
  hint: string,
  on: boolean,
  sent: (on: boolean) => ExpressionsMessage,
) =>
  h.label.class(cn("flex cursor-pointer items-start gap-3 text-sm")).children(
    h.input
      .class(cn("mt-0.5 size-4 shrink-0 accent-(--primary)"))
      .attr("type", "checkbox")
      .checked(on)
      .on("change", ({ checked }) => sent(checked)),
    h.span
      .class(cn("flex flex-col gap-0.5"))
      .children(label, h.span.class(cn("text-muted-foreground")).children(hint)),
  );

const Field = <C extends View.Children<ExpressionsMessage>>(
  h: H,
  label: string,
  hint: string,
  children: C,
) =>
  h.label
    .class(cn("flex flex-col gap-1.5"))
    .children(
      h.span.class(cn("text-sm font-medium")).children(label),
      children,
      h.span.class(cn("text-xs text-muted-foreground")).children(hint),
    );

const view = ExpressionsDef.fragment((h, model: ExpressionsModel) => {
  const settings = AsyncResult.getOrElse(h.queries.settings, () => undefined);
  const now = shown(settings, model.draft);
  const dirty = Object.values(model.draft).some((value) => value !== null);
  return Panel(
    h,
    "Expressions",
    "Shows a sprite beside the chat for what the last message sounds like.",
  ).children(
    Toggle(
      h,
      "Classify each reply",
      "A quiet generation names the expression once a reply is in. It costs one short request per reply.",
      now.api === LLM,
      (on) => ExpressionsMessage.ToggledClassifier({ on }),
    ),
    now.api === LLM &&
      Field(h, "Classifier prompt", "{{labels}} stands for the labels the answer may name.", [
        h.textarea
          .class(cn(input, "h-auto min-h-24 py-2 leading-6"))
          .attrs({ rows: "4", placeholder: "Classify the emotion of the last message…" })
          .value(now.prompt)
          .on("input", ({ value }) => ExpressionsMessage.UpdatedPrompt({ text: value })),
      ]),
    Field(
      h,
      "Fallback expression",
      "Shown when the answer names no label. Empty shows no sprite at all.",
      [
        h.input
          .class(input)
          .attr("placeholder", "neutral")
          .value(now.fallback)
          .on("input", ({ value }) => ExpressionsMessage.UpdatedFallback({ text: value })),
      ],
    ),
    Field(h, "Labels of your own", "Besides the 28 built-in ones, comma separated.", [
      h.input
        .class(input)
        .attr("placeholder", "smug, sleepy, …")
        .value(now.labels)
        .on("input", ({ value }) => ExpressionsMessage.UpdatedLabels({ text: value })),
    ]),
    Toggle(
      h,
      "Only labels with a sprite",
      "The answer may name none the character has no picture for.",
      now.availableOnly,
      (on) => ExpressionsMessage.ToggledAvailableOnly({ on }),
    ),
    Toggle(
      h,
      "Show a label's alternates",
      "A label with several sprites shows another of them each reply.",
      now.alternates,
      (on) => ExpressionsMessage.ToggledAlternates({ on }),
    ),
    Note(h, model.error, "error"),
    Note(h, model.status),
    h.div
      .class(cn("flex items-center gap-2"))
      .children(
        dirty &&
          h.button
            .class(quietButton)
            .attr("type", "button")
            .on("click", ExpressionsMessage.ClickedDiscard())
            .children("Discard"),
        h.button
          .class(saveButton)
          .attr("type", "button")
          .disabled(!dirty)
          .on("click", ExpressionsMessage.ClickedSave())
          .children("Save expressions"),
      ),
  );
});

/** The settings panel of SillyTavern's `expressions` extension. */
export const ExpressionsNoDeps = ExpressionsDef.make({
  init: () => ({ draft: empty, status: "", error: "" }),
  update: {
    ToggledClassifier: ($, { on }) =>
      $.evolve({ draft: (draft) => ({ ...draft, api: on ? LLM : NONE }), status: "" }),
    ToggledAvailableOnly: ($, { on }) =>
      $.evolve({ draft: (draft) => ({ ...draft, availableOnly: on }), status: "" }),
    ToggledAlternates: ($, { on }) =>
      $.evolve({ draft: (draft) => ({ ...draft, alternates: on }), status: "" }),
    UpdatedPrompt: ($, { text }) =>
      $.evolve({ draft: (draft) => ({ ...draft, prompt: text }), status: "" }),
    UpdatedFallback: ($, { text }) =>
      $.evolve({ draft: (draft) => ({ ...draft, fallback: text }), status: "" }),
    UpdatedLabels: ($, { text }) =>
      $.evolve({ draft: (draft) => ({ ...draft, labels: text }), status: "" }),
    ClickedDiscard: ($) => $.evolve({ draft: empty, status: "", error: "" }),
    ClickedSave: ($) => {
      const now = shown(
        AsyncResult.getOrElse($.queries.settings, () => undefined),
        $.model.draft,
      );
      return $.evolve({ status: "", error: "" }).run(
        SaveExpressions.make({
          api: now.api,
          prompt: now.prompt,
          fallback: now.fallback,
          labels: labelsOf(now.labels),
          availableOnly: now.availableOnly,
          alternates: now.alternates,
        }),
      );
    },
    SucceededSave: ($) => $.evolve({ draft: empty, status: "Saved.", error: "" }),
    FailedSave: ($, { reason }) => $.evolve({ error: reason, status: "" }),
  },
  view,
});

export const Expressions = ExpressionsNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ReadExpressionSettings.layer, SaveExpressions.layer).pipe(
      Layer.provide(Taverne.layer()),
    ),
  ),
);
