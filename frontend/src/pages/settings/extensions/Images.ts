import { Command, Component, Query, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { type Keys_Provider, Sd_Drawing, Sd_Settings } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { input, Note, Panel, quietButton, saveButton } from "../../../components/ui/Panel.ts";
import { ListKeys, reachable } from "../../../queries/settings/connection/ListKeys.ts";
import { orUndefined, SettingsTag } from "../../../queries/tags.ts";
import { modeLabels } from "../../chat/extensions/images/draw.ts";

/** The image generation settings, every key at its default. */
export class ReadImageSettings extends Query.Service<ReadImageSettings>()(
  "queries/ReadImageSettings",
  { success: Sd_Settings, error: Schema.String, staleTime: "10 seconds", tags: [SettingsTag] },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.showImageSettings(undefined));
    }),
  );
}

/**
 * The OpenRouter models that answer with pictures. It asks the provider, so
 * it is kept a while and is asked only once there is a key.
 */
export class ListImageModels extends Query.Service<ListImageModels>()("queries/ListImageModels", {
  success: Schema.Array(Sd_Drawing),
  error: Schema.String,
  staleTime: "10 minutes",
  tags: [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () =>
        taverne.listImageModels(undefined).pipe(
          Effect.map(({ models }) => models),
          withReason,
        );
    }),
  );
}

const ImagesMessage = UiSchema.TaggedEnum({
  PickedModel: { id: Schema.String },
  UpdatedText: { key: Schema.String, value: Schema.String },
  UpdatedSize: { key: Schema.String, value: Schema.Number },
  UpdatedTemplate: { mode: Schema.String, value: Schema.String },
  ClickedSave: {},
  ClickedDiscard: {},
  SucceededSave: {},
  FailedSave: { reason: Schema.String },
});
type ImagesMessage = typeof ImagesMessage.Type;

/** What a change sends: only the keys the panel touched. */
const Draft = Schema.Record(Schema.String, Schema.Json);

class SaveImageSettings extends Command.Service<SaveImageSettings>()("settings/SaveImageSettings", {
  args: { changed: Draft },
  success: ImagesMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ changed }) =>
        withReason(taverne.changeImageSettings({ payload: changed })).pipe(
          Effect.match({
            onSuccess: () => ImagesMessage.SucceededSave(),
            onFailure: (reason) => ImagesMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

const ImagesModel = Schema.Struct({
  draft: Draft,
  templates: Schema.Record(Schema.String, Schema.String),
  status: Schema.String,
  error: Schema.String,
});
type ImagesModel = typeof ImagesModel.Type;

const ImagesDef = Html.component({
  name: "Images",
  model: ImagesModel,
  message: ImagesMessage,
  queries: {
    settings: { query: ReadImageSettings, args: () => ({}) },
    keys: { query: ListKeys, args: () => ({}) },
    models: {
      query: ListImageModels,
      args: ({ queries }) =>
        reachable(orUndefined(queries.keys) ?? [], "openrouter") ? {} : undefined,
    },
  },
});

type H = Html.H<ImagesMessage>;

/** One setting of the answer, which carries every key the server knows. */
const held = (settings: Sd_Settings | undefined, key: string): unknown =>
  (settings as Record<string, unknown> | undefined)?.[key];

const text = (settings: Sd_Settings | undefined, key: string): string => {
  const found = held(settings, key);
  return typeof found === "string" ? found : "";
};

const size = (settings: Sd_Settings | undefined, key: string): number => {
  const found = held(settings, key);
  return typeof found === "number" ? found : 512;
};

/** The templates as the settings hold them, by the mode's number. */
const templatesOf = (settings: Sd_Settings | undefined): Record<string, string> => {
  const held = settings?.prompts;
  if (held === undefined || held === null) return {};
  const out: Record<string, string> = {};
  for (const [key, value] of Object.entries(held)) {
    if (typeof value === "string") out[key] = value;
  }
  return out;
};

const Field = (h: H, key: string, label: string, hint: string, value: string) =>
  h.label.class(cn("flex flex-col gap-1.5")).children(
    h.span.class(cn("text-sm font-medium")).children(label),
    h.input
      .class(input)
      .attrs({ type: "text" })
      .value(value)
      .on("input", ({ value: typed }) => ImagesMessage.UpdatedText({ key, value: typed })),
    h.span.class(cn("text-xs text-muted-foreground")).children(hint),
  );

const Size = (h: H, key: string, label: string, value: number) =>
  h.label.class(cn("flex flex-col gap-1.5")).children(
    h.span.class(cn("text-sm font-medium")).children(label),
    h.input
      .class(input)
      .attrs({ type: "number", min: "64", max: "2048", step: "64" })
      .value(String(value))
      .on("input", ({ value: typed }) => ImagesMessage.UpdatedSize({ key, value: Number(typed) })),
  );

const Template = (h: H, mode: string, label: string, value: string) =>
  h.label.class(cn("flex flex-col gap-1.5")).children(
    h.span.class(cn("text-sm font-medium")).children(label),
    h.textarea
      .class(cn(input, "h-24 resize-y py-2 leading-5"))
      .attr("rows", "4")
      .value(value)
      .on("input", ({ value: typed }) => ImagesMessage.UpdatedTemplate({ mode, value: typed })),
  );

/** The modes whose template the panel edits, by SillyTavern's own numbers. */
const editable: ReadonlyArray<readonly [string, string]> = [
  ["0", modeLabels.you],
  ["5", modeLabels.face],
  ["1", modeLabels.me],
  ["2", modeLabels.scene],
  ["4", modeLabels.last],
  ["7", modeLabels.background],
  ["-1", "The chat message a picture goes into"],
];

const Models = (
  h: H,
  options: {
    readonly chosen: string;
    readonly listed: ReadonlyArray<{ readonly id: string; readonly name: string }>;
    readonly failed: string;
  },
) => {
  const { chosen, listed, failed } = options;
  return h.div.class(cn("flex flex-col gap-2")).children(
    h.select
      .class(cn("h-9 w-full rounded-md border border-border bg-input px-2 text-sm"))
      .attr("aria-label", "Image model")
      .value(chosen)
      .on("change", ({ value }) => ImagesMessage.PickedModel({ id: value }))
      .children(
        h.option.attr("value", "").children("No model chosen"),
        ...listed.map((found) => h.option.attr("value", found.id).children(found.name)),
      ),
    Note(h, failed, "error"),
  );
};

const modelsFailure = (
  keys: ReadonlyArray<Keys_Provider> | undefined,
  models: AsyncResult.AsyncResult<unknown, string>,
) => {
  if (keys !== undefined && !reachable(keys, "openrouter"))
    return "Pictures are drawn through OpenRouter. Set an OpenRouter key under Connection to pick a model.";
  return AsyncResult.isFailure(models) ? "The model list could not be read." : "";
};

const view = ImagesDef.fragment((h, model: ImagesModel) => {
  const settings = orUndefined(h.queries.settings);
  const held = templatesOf(settings);
  const dirty = Object.keys(model.draft).length > 0 || Object.keys(model.templates).length > 0;
  const drafted = (key: string) => (model.draft[key] as string | undefined) ?? text(settings, key);
  const sized = (key: string) => (model.draft[key] as number | undefined) ?? size(settings, key);
  return h.div.class(cn("flex flex-col gap-4")).children(
    Panel(h, "Model", "An OpenRouter model whose output includes pictures draws them.").children(
      Models(h, {
        chosen: drafted("model"),
        listed: orUndefined(h.queries.models) ?? [],
        failed: modelsFailure(orUndefined(h.queries.keys), h.queries.models),
      }),
    ),
    Panel(h, "Size", "OpenRouter is sent the closest aspect ratio, not the pixels.").children(
      h.div
        .class(cn("grid gap-4 sm:grid-cols-2"))
        .children(
          Size(h, "width", "Width", sized("width")),
          Size(h, "height", "Height", sized("height")),
        ),
    ),
    Panel(h, "Prefixes", "What goes round every prompt.").children(
      Field(
        h,
        "prompt_prefix",
        "Prompt prefix",
        "Goes before the prompt, or replaces {prompt} inside it.",
        drafted("prompt_prefix"),
      ),
      Field(
        h,
        "negative_prompt",
        "Negative prompt",
        "Kept beside the picture: OpenRouter takes no negative prompt.",
        drafted("negative_prompt"),
      ),
    ),
    Panel(h, "Templates", "What the model is asked to write the prompt with.").children(
      ...editable.map(([mode, label]) =>
        Template(h, mode, label, model.templates[mode] ?? held[mode] ?? ""),
      ),
    ),
    h.div
      .class(cn("flex items-center justify-end gap-2"))
      .children(
        Note(h, model.error, "error"),
        Note(h, model.status),
        h.button
          .class(quietButton)
          .attr("type", "button")
          .disabled(!dirty)
          .on("click", ImagesMessage.ClickedDiscard())
          .children("Discard"),
        h.button
          .class(saveButton)
          .attr("type", "button")
          .disabled(!dirty)
          .on("click", ImagesMessage.ClickedSave())
          .children("Save"),
      ),
  );
});

const clean = { draft: {}, templates: {}, status: "", error: "" };

const ImagesNoDepsInner = ImagesDef.make({
  init: () => clean,
  update: {
    PickedModel: ($, { id }) =>
      $.evolve({ draft: (draft) => ({ ...draft, model: id }), status: "", error: "" }),
    UpdatedText: ($, { key, value }) =>
      $.evolve({ draft: (draft) => ({ ...draft, [key]: value }), status: "" }),
    UpdatedSize: ($, { key, value }) =>
      $.evolve({ draft: (draft) => ({ ...draft, [key]: value }), status: "" }),
    UpdatedTemplate: ($, { mode, value }) =>
      $.evolve({ templates: (held) => ({ ...held, [mode]: value }), status: "" }),
    ClickedSave: ($) => {
      const settings = orUndefined($.queries.settings);
      const changed = { ...$.model.draft };
      if (Object.keys($.model.templates).length > 0) {
        changed.prompts = { ...templatesOf(settings), ...$.model.templates };
      }
      return $.evolve({ status: "", error: "" }).run(SaveImageSettings.make({ changed }));
    },
    ClickedDiscard: ($) => $.evolve(clean),
    SucceededSave: ($) => $.evolve({ ...clean, status: "Saved." }),
    FailedSave: ($, { reason }) => $.evolve({ error: reason }),
  },
  view,
});

/** The settings tab for image generation: the model, the size, the prefixes and the templates. */
export const ImagesNoDeps = ImagesNoDepsInner;

export const Images = ImagesNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ReadImageSettings.layer,
      ListKeys.layer,
      ListImageModels.layer,
      SaveImageSettings.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
