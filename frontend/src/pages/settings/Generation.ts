import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { Note, Panel, quietButton, saveButton } from "../../components/ui/Panel.ts";
import { Unsaved } from "../../components/unsaved/Unsaved.ts";
import { ListPresets } from "../../queries/settings/presets/ListPresets.ts";
import { Preset, ReadPreset } from "../../queries/settings/presets/ReadPreset.ts";
import { SettingsTag } from "../../queries/tags.ts";

const GenerationMessage = UiSchema.TaggedEnum({
  PickedPreset: { name: Schema.String },
  UpdatedSetting: { key: Schema.String, value: Schema.Number },
  ClickedSave: {},
  ClickedDiscard: {},
  SucceededSave: {},
  FailedSave: { reason: Schema.String },
});
type GenerationMessage = typeof GenerationMessage.Type;

class PickPreset extends Command.Service<PickPreset>()("settings/PickPreset", {
  args: { name: Schema.String },
  success: GenerationMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ name }) =>
        withReason(taverne.pickActivePreset({ payload: { name } })).pipe(
          Effect.match({
            onSuccess: () => GenerationMessage.SucceededSave(),
            onFailure: (reason) => GenerationMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

class SavePreset extends Command.Service<SavePreset>()("settings/SavePreset", {
  args: { name: Schema.String, preset: Preset },
  success: GenerationMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ name, preset }) =>
        withReason(taverne.savePreset(name, { payload: preset })).pipe(
          Effect.match({
            onSuccess: () => GenerationMessage.SucceededSave(),
            onFailure: (reason) => GenerationMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

interface Setting {
  readonly key: string;
  readonly label: string;
  readonly hint: string;
  readonly min: number;
  readonly max: number;
  readonly step: number;
}

const samplers: ReadonlyArray<Setting> = [
  {
    key: "temperature",
    label: "Temperature",
    hint: "Higher is more surprising.",
    min: 0,
    max: 2,
    step: 0.05,
  },
  {
    key: "top_p",
    label: "Top P",
    hint: "Keeps the likeliest words up to this share.",
    min: 0,
    max: 1,
    step: 0.01,
  },
  {
    key: "min_p",
    label: "Min P",
    hint: "Drops words far less likely than the best one.",
    min: 0,
    max: 1,
    step: 0.01,
  },
  {
    key: "frequency_penalty",
    label: "Frequency penalty",
    hint: "Discourages repeating words.",
    min: -2,
    max: 2,
    step: 0.05,
  },
  {
    key: "presence_penalty",
    label: "Presence penalty",
    hint: "Nudges towards new topics.",
    min: -2,
    max: 2,
    step: 0.05,
  },
  {
    key: "repetition_penalty",
    label: "Repetition penalty",
    hint: "1 leaves the text alone.",
    min: 0,
    max: 2,
    step: 0.01,
  },
];

const lengths: ReadonlyArray<Setting> = [
  {
    key: "openai_max_tokens",
    label: "Response length",
    hint: "Tokens a reply may use.",
    min: 16,
    max: 8192,
    step: 16,
  },
  {
    key: "openai_max_context",
    label: "Context size",
    hint: "Tokens of card, lore and chat sent each time.",
    min: 1024,
    max: 200_000,
    step: 1024,
  },
];

const GenerationModel = Schema.Struct({
  draft: Schema.Record(Schema.String, Schema.Number),
  status: Schema.String,
  error: Schema.String,
});
type GenerationModel = typeof GenerationModel.Type;

const orUndefined = <A, E>(result: AsyncResult.AsyncResult<A, E>): A | undefined =>
  AsyncResult.getOrElse(result, () => undefined);

const GenerationDef = Html.component({
  name: "Generation",
  model: GenerationModel,
  message: GenerationMessage,
  queries: {
    presets: { query: ListPresets, args: () => ({}) },
    preset: {
      query: ReadPreset,
      args: ({ queries }) => {
        const name = orUndefined(queries.presets)?.active;
        return name === undefined || name === null ? undefined : { name };
      },
    },
  },
});

type H = Html.H<GenerationMessage>;

const numberOf = (preset: Preset | undefined, key: string, fallback: number) => {
  const value = preset?.[key];
  return typeof value === "number" ? value : fallback;
};

const Slider = (h: H, setting: Setting, value: number, changed: boolean) =>
  h.label.class(cn("grid grid-cols-[1fr_auto] items-center gap-x-4 gap-y-1.5")).children(
    h.span
      .class(cn("text-sm font-medium"))
      .children(setting.label, changed && h.span.class(cn("ml-1.5 text-primary")).children("•")),
    h.span.class(cn("text-sm tabular-nums text-muted-foreground")).children(String(value)),
    h.input
      .class(cn("col-span-2 w-full accent-(--primary)"))
      .attrs({
        type: "range",
        min: String(setting.min),
        max: String(setting.max),
        step: String(setting.step),
      })
      .value(String(value))
      .on("input", ({ value }) =>
        GenerationMessage.UpdatedSetting({ key: setting.key, value: Number(value) }),
      ),
    h.span.class(cn("col-span-2 text-xs text-muted-foreground")).children(setting.hint),
  );

const Sliders = (
  h: H,
  settings: ReadonlyArray<Setting>,
  preset: Preset | undefined,
  draft: GenerationModel["draft"],
) =>
  h.div
    .class(cn("grid gap-5 sm:grid-cols-2"))
    .children(
      ...settings.map((setting) =>
        Slider(
          h,
          setting,
          draft[setting.key] ?? numberOf(preset, setting.key, setting.min),
          draft[setting.key] !== undefined,
        ),
      ),
    );

const view = GenerationDef.fragment((h, model: GenerationModel) => {
  const presets = orUndefined(h.queries.presets);
  const preset = orUndefined(h.queries.preset);
  const dirty = Object.keys(model.draft).length > 0;
  return h.div.class(cn("flex flex-col gap-4")).children(
    Panel(h, "Preset", "Samplers, lengths and prompts come from the preset in use.").children(
      h.select
        .class(cn("h-9 rounded-md border border-border bg-input px-2 text-sm"))
        .attr("aria-label", "Preset")
        .value(presets?.active ?? "")
        .on("change", ({ value }) => GenerationMessage.PickedPreset({ name: value }))
        .children(
          ...(presets?.names ?? []).map((name) => h.option.attr("value", name).children(name)),
        ),
    ),
    Panel(h, "Sampling", "How the model picks each next word.").children(
      Sliders(h, samplers, preset, model.draft),
    ),
    Panel(h, "Length", "How much is sent and how much may come back.").children(
      Sliders(h, lengths, preset, model.draft),
    ),
    h.div.class(cn("flex items-center justify-end gap-2")).children(
      Note(h, model.error, "error"),
      Note(h, model.status),
      h.button
        .class(quietButton)
        .attr("type", "button")
        .disabled(!dirty)
        .on("click", GenerationMessage.ClickedDiscard())
        .children("Discard"),
      h.button
        .class(saveButton)
        .attr("type", "button")
        .disabled(!dirty || preset === undefined)
        .on("click", GenerationMessage.ClickedSave())
        .children("Save preset"),
    ),
    Unsaved(h, { props: { dirty } }),
  );
});

const GenerationNoDepsInner = GenerationDef.make({
  init: () => ({ draft: {}, status: "", error: "" }),
  update: {
    PickedPreset: ($, { name }) =>
      $.evolve({ draft: {}, status: "", error: "" }).run(PickPreset.make({ name })),
    UpdatedSetting: ($, { key, value }) =>
      $.evolve({ draft: (draft) => ({ ...draft, [key]: value }), status: "" }),
    ClickedSave: ($) => {
      const name = orUndefined($.queries.presets)?.active;
      const preset = orUndefined($.queries.preset);
      if (name === undefined || name === null || preset === undefined) return $.model;
      return $.evolve({ status: "", error: "" }).run(
        SavePreset.make({ name, preset: { ...preset, ...$.model.draft } }),
      );
    },
    ClickedDiscard: ($) => $.evolve({ draft: {}, status: "", error: "" }),
    SucceededSave: ($) => $.evolve({ draft: {}, status: "Saved.", error: "" }),
    FailedSave: ($, { reason }) => $.evolve({ error: reason }),
  },
  view,
});

/** The settings tab for the preset in use and its samplers and lengths. */
export const GenerationNoDeps = GenerationNoDepsInner;

export const Generation = GenerationNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ListPresets.layer, ReadPreset.layer, PickPreset.layer, SavePreset.layer).pipe(
      Layer.provide(Taverne.layer()),
    ),
  ),
);
