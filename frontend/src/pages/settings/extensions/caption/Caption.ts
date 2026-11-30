import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import type { Caption_Settings } from "../../../../api/generated.ts";
import { Taverne, withReason } from "../../../../api/Taverne.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { input, Note, Panel, quietButton, saveButton } from "../../../../components/ui/Panel.ts";
import { ListModels } from "../../../../queries/settings/ListModels.ts";
import { SettingsTag } from "../../../../queries/tags.ts";
import { ReadCaptionSettings } from "./queries.ts";

const CaptionMessage = UiSchema.TaggedEnum({
  PickedModel: { id: Schema.String },
  UpdatedPrompt: { text: Schema.String },
  UpdatedTemplate: { text: Schema.String },
  ToggledSwitch: {
    key: Schema.Literals(["auto_mode", "refine_mode", "show_in_chat"]),
    on: Schema.Boolean,
  },
  ClickedSave: {},
  ClickedDiscard: {},
  SucceededSave: {},
  FailedSave: { reason: Schema.String },
});
type CaptionMessage = typeof CaptionMessage.Type;

/** What a save sends: the keys the panel changed, and no others. */
const Changed = Schema.Record(Schema.String, Schema.Union([Schema.String, Schema.Boolean]));
type Changed = typeof Changed.Type;

class SaveCaptionSettings extends Command.Service<SaveCaptionSettings>()(
  "settings/SaveCaptionSettings",
  { args: { changed: Changed }, success: CaptionMessage, invalidates: () => [SettingsTag] },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ changed }) =>
        withReason(taverne.changeCaptionSettings({ payload: changed })).pipe(
          Effect.match({
            onSuccess: () => CaptionMessage.SucceededSave(),
            onFailure: (reason) => CaptionMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

const CaptionModel = Schema.Struct({
  draft: Changed,
  status: Schema.String,
  error: Schema.String,
});
type CaptionModel = typeof CaptionModel.Type;

/** The settings the panel writes as text, and the ones it writes as a switch. */
type Written = "multimodal_model" | "prompt" | "template";
type Switched = "auto_mode" | "refine_mode" | "show_in_chat";

interface Switch {
  readonly key: Switched;
  readonly label: string;
  readonly hint: string;
}

const switches: ReadonlyArray<Switch> = [
  {
    key: "auto_mode",
    label: "Caption on attach",
    hint: "A picture you attach is captioned without asking.",
  },
  {
    key: "refine_mode",
    label: "Review before sending",
    hint: "SillyTavern's refine mode. taverne always puts the message in the composer to edit.",
  },
  {
    key: "show_in_chat",
    label: "Show the picture in the chat",
    hint: "Kept for SillyTavern, which hides a captioned picture without it.",
  },
];

const orUndefined = <A, E>(result: AsyncResult.AsyncResult<A, E>): A | undefined =>
  AsyncResult.getOrElse(result, () => undefined);

const CaptionDef = Html.component({
  name: "Caption",
  model: CaptionModel,
  message: CaptionMessage,
  queries: {
    settings: { query: ReadCaptionSettings, args: () => ({}) },
    models: { query: ListModels, args: () => ({}) },
  },
});

type H = Html.H<CaptionMessage>;

const text = (settings: Caption_Settings | undefined, draft: Changed, key: Written) => {
  const drafted = draft[key];
  if (typeof drafted === "string") return drafted;
  const held = settings?.[key];
  return typeof held === "string" ? held : "";
};

const on = (settings: Caption_Settings | undefined, draft: Changed, key: Switched) => {
  const drafted = draft[key];
  if (typeof drafted === "boolean") return drafted;
  return settings?.[key] === true;
};

const Toggle = (h: H, item: Switch, checked: boolean) =>
  h.label.class(cn("flex items-start gap-3")).children(
    h.input
      .class(cn("mt-0.5 size-4 shrink-0 accent-(--primary)"))
      .attr("type", "checkbox")
      .checked(checked)
      .on("change", ({ checked: now }) => CaptionMessage.ToggledSwitch({ key: item.key, on: now })),
    h.span
      .class(cn("flex flex-col gap-0.5"))
      .children(
        h.span.class(cn("text-sm font-medium")).children(item.label),
        h.span.class(cn("text-xs text-muted-foreground")).children(item.hint),
      ),
  );

const view = CaptionDef.fragment((h, model: CaptionModel) => {
  const settings = orUndefined(h.queries.settings);
  const seeing = (orUndefined(h.queries.models) ?? []).filter(({ inputs }) =>
    inputs.includes("image"),
  );
  const picked = text(settings, model.draft, "multimodal_model");
  const dirty = Object.keys(model.draft).length > 0;
  return h.div.class(cn("flex flex-col gap-4")).children(
    Panel(
      h,
      "Captioning",
      "A model that can see tells the model that cannot what a picture you send holds.",
    ).children(
      h.label.class(cn("flex flex-col gap-1.5")).children(
        h.span.class(cn("text-sm font-medium")).children("Model"),
        h.select
          .class(cn("h-9 rounded-md border border-border bg-input px-2 text-sm"))
          .value(picked)
          .on("change", ({ value }) => CaptionMessage.PickedModel({ id: value }))
          .children(
            h.option.attr("value", "").children("Pick a model"),
            ...(seeing.some(({ id }) => id === picked) || picked === ""
              ? []
              : [h.option.attr("value", picked).children(`${picked} (not on offer)`)]),
            ...seeing.map((found) => h.option.attr("value", found.id).children(found.name)),
          ),
        Note(
          h,
          seeing.length === 0
            ? "No model on offer takes pictures. Set the OpenRouter key under Connection to see the list."
            : "Only the models whose OpenRouter input takes pictures are listed.",
        ),
      ),
      h.label.class(cn("flex flex-col gap-1.5")).children(
        h.span.class(cn("text-sm font-medium")).children("Prompt"),
        h.input
          .class(input)
          .attr("placeholder", "What's in this image?")
          .value(text(settings, model.draft, "prompt"))
          .on("input", ({ value }) => CaptionMessage.UpdatedPrompt({ text: value })),
        Note(h, "What the seeing model is asked. Macros are resolved."),
      ),
      h.label.class(cn("flex flex-col gap-1.5")).children(
        h.span.class(cn("text-sm font-medium")).children("Message"),
        h.textarea
          .class(cn(input, "h-auto min-h-20 resize-y py-2"))
          .attrs({ rows: "3", placeholder: "[{{user}} sends {{char}} a picture…" })
          .value(text(settings, model.draft, "template"))
          .on("input", ({ value }) => CaptionMessage.UpdatedTemplate({ text: value })),
        Note(h, "The caption goes in at {{caption}}, and is added at the end without it."),
      ),
    ),
    Panel(h, "When to caption", "How a picture reaches the chat.").children(
      ...switches.map((item) => Toggle(h, item, on(settings, model.draft, item.key))),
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
          .on("click", CaptionMessage.ClickedDiscard())
          .children("Discard"),
        h.button
          .class(saveButton)
          .attr("type", "button")
          .disabled(!dirty)
          .on("click", CaptionMessage.ClickedSave())
          .children("Save captioning"),
      ),
  );
});

const CaptionNoDepsInner = CaptionDef.make({
  init: () => ({ draft: {}, status: "", error: "" }),
  update: {
    PickedModel: ($, { id }) =>
      $.evolve({ draft: (draft) => ({ ...draft, multimodal_model: id }), status: "" }),
    UpdatedPrompt: ($, { text: typed }) =>
      $.evolve({ draft: (draft) => ({ ...draft, prompt: typed }), status: "" }),
    UpdatedTemplate: ($, { text: typed }) =>
      $.evolve({ draft: (draft) => ({ ...draft, template: typed }), status: "" }),
    ToggledSwitch: ($, { key, on: now }) =>
      $.evolve({ draft: (draft) => ({ ...draft, [key]: now }), status: "" }),
    ClickedSave: ($) =>
      Object.keys($.model.draft).length === 0
        ? $.model
        : $.evolve({ status: "", error: "" }).run(
            SaveCaptionSettings.make({ changed: $.model.draft }),
          ),
    ClickedDiscard: ($) => $.evolve({ draft: {}, status: "", error: "" }),
    SucceededSave: ($) => $.evolve({ draft: {}, status: "Saved.", error: "" }),
    FailedSave: ($, { reason }) => $.evolve({ error: reason }),
  },
  view,
});

/** The settings tab for captioning: which model sees, what it is asked, and the message. */
export const CaptionNoDeps = CaptionNoDepsInner;

export const Caption = CaptionNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ReadCaptionSettings.layer, ListModels.layer, SaveCaptionSettings.layer).pipe(
      Layer.provide(Taverne.layer()),
    ),
  ),
);
