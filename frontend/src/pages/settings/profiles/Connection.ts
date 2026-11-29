import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Check, KeyRound } from "lucide";
import type { Keys_Provider, Models_Shown } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { input, Note, Panel, saveButton } from "../../../components/ui/Panel.ts";
import { ListKeys, openRouterOf } from "../../../queries/settings/ListKeys.ts";
import { ListModels } from "../../../queries/settings/ListModels.ts";
import { ListPresets } from "../../../queries/settings/presets/ListPresets.ts";
import { Preset, ReadPreset } from "../../../queries/settings/presets/ReadPreset.ts";
import { SettingsTag } from "../../../queries/tags.ts";

const ConnectionMessage = UiSchema.TaggedEnum({
  UpdatedKey: { text: Schema.String },
  SubmittedKey: {},
  UpdatedFilter: { text: Schema.String },
  PickedModel: { id: Schema.String },
  SucceededSave: { what: Schema.String },
  FailedSave: { reason: Schema.String },
});
type ConnectionMessage = typeof ConnectionMessage.Type;

const saved = <A, E, R>(call: Effect.Effect<A, E, R>, what: string) =>
  withReason(call).pipe(
    Effect.match({
      onSuccess: () => ConnectionMessage.SucceededSave({ what }),
      onFailure: (reason) => ConnectionMessage.FailedSave({ reason }),
    }),
  );

class AddKey extends Command.Service<AddKey>()("settings/AddKey", {
  args: { key: Schema.String },
  success: ConnectionMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ key }) =>
        saved(
          taverne.addKey("openrouter", { payload: { key, label: "taverne" } }),
          "The key is saved.",
        );
    }),
  );
}

class SaveModel extends Command.Service<SaveModel>()("settings/SaveModel", {
  args: { name: Schema.String, preset: Preset, model: Schema.String },
  success: ConnectionMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ name, preset, model }) =>
        saved(
          taverne.savePreset(name, { payload: { ...preset, openrouter_model: model } }),
          `Replies now come from ${model}.`,
        );
    }),
  );
}

const ConnectionModel = Schema.Struct({
  key: Schema.String,
  filter: Schema.String,
  status: Schema.String,
  error: Schema.String,
});

const orUndefined = <A, E>(result: AsyncResult.AsyncResult<A, E>): A | undefined =>
  AsyncResult.getOrElse(result, () => undefined);

const ConnectionDef = Html.component({
  name: "Connection",
  model: ConnectionModel,
  message: ConnectionMessage,
  queries: {
    keys: { query: ListKeys, args: () => ({}) },
    models: { query: ListModels, args: () => ({}) },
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

type H = Html.H<ConnectionMessage>;

const keyStatus = (provider: Keys_Provider | null | undefined): string => {
  if (provider === undefined) return "Checking…";
  const active = provider?.keys.find((key) => key.active);
  const shown = active?.hint.replaceAll("*", "") ?? "";
  if (active !== undefined)
    return shown === "" ? "A key is in use." : `A key ending ${shown} is in use.`;
  if (provider?.origin === "environment") return "The server's environment holds the key.";
  return "No key yet. Make one at openrouter.ai/keys and paste it here.";
};

const KeyPanel = (
  h: H,
  model: typeof ConnectionModel.Type,
  provider: Keys_Provider | null | undefined,
) =>
  Panel(h, "OpenRouter key", "Every reply is asked from OpenRouter with this key.").children(
    h.p
      .class(cn("flex items-center gap-2 text-sm"))
      .children(Icon(h, KeyRound, "size-4 text-muted-foreground"), keyStatus(provider)),
    h.form
      .class(cn("flex gap-2"))
      .on("submit", ConnectionMessage.SubmittedKey())
      .children(
        h.input
          .class(cn(input, "font-mono"))
          .attrs({
            type: "password",
            "aria-label": "New OpenRouter key",
            placeholder: "sk-or-…",
            autocomplete: "off",
          })
          .value(model.key)
          .on("input", ({ value }) => ConnectionMessage.UpdatedKey({ text: value })),
        h.button
          .class(saveButton)
          .attr("type", "submit")
          .disabled(model.key.trim() === "")
          .children("Save key"),
      ),
  );

const perMillion = (price: number) =>
  price === 0 ? "free" : `$${(price * 1_000_000).toFixed(price * 1_000_000 < 1 ? 2 : 1)}`;

const contextOf = (tokens: number) =>
  tokens >= 1_000_000 ? `${Math.round(tokens / 100_000) / 10}M` : `${Math.round(tokens / 1000)}k`;

const ModelRow = (h: H, model: Models_Shown, chosen: boolean) =>
  h.button
    .class(
      cn(
        "flex w-full items-center gap-3 rounded-md px-3 py-2 text-left transition-colors hover:bg-accent",
        chosen && "bg-primary/12 ring-1 ring-primary/40",
      ),
    )
    .attrs({ type: "button", "aria-pressed": chosen ? "true" : "false" })
    .on("click", ConnectionMessage.PickedModel({ id: model.id }))
    .children(
      h.span
        .class(cn("flex min-w-0 flex-1 flex-col"))
        .children(
          h.span.class(cn("truncate text-sm font-medium")).children(model.name),
          h.span.class(cn("truncate font-mono text-xs text-muted-foreground")).children(model.id),
        ),
      h.span
        .class(cn("shrink-0 text-right text-xs text-muted-foreground tabular-nums"))
        .children(
          `${contextOf(model.context_length)} · ${perMillion(model.prompt_price)} in · ${perMillion(model.completion_price)} out`,
        ),
      h.span
        .class(cn("flex size-5 shrink-0 items-center justify-center text-primary"))
        .children(chosen && Icon(h, Check, "size-4")),
    );

const matches = (filter: string) => {
  const words = filter.toLowerCase().split(/\s+/).filter(Boolean);
  return (model: Models_Shown) =>
    words.every((word) => `${model.name} ${model.id}`.toLowerCase().includes(word));
};

const ModelPanel = (
  h: H,
  filter: string,
  models: AsyncResult.AsyncResult<ReadonlyArray<Models_Shown>, string>,
  current: string,
) => {
  const all = AsyncResult.getOrElse(models, () => []);
  const shown = all.filter(matches(filter)).slice(0, 80);
  return Panel(
    h,
    "Model",
    current === "" ? "Pick the model replies come from." : `Replies come from ${current}.`,
  ).children(
    h.input
      .class(input)
      .attrs({
        type: "search",
        "aria-label": "Find a model",
        placeholder: `Find among ${all.length} models…`,
      })
      .value(filter)
      .on("input", ({ value }) => ConnectionMessage.UpdatedFilter({ text: value })),
    AsyncResult.isFailure(models)
      ? Note(h, "OpenRouter did not list its models. Check the key above.", "error")
      : h.div
          .class(cn("-mx-2 flex max-h-[26rem] flex-col gap-0.5 overflow-y-auto px-2"))
          .children(...shown.map((model) => ModelRow(h, model, model.id === current))),
  );
};

const view = ConnectionDef.fragment((h, model: typeof ConnectionModel.Type) => {
  const preset = orUndefined(h.queries.preset);
  const current = typeof preset?.openrouter_model === "string" ? preset.openrouter_model : "";
  return h.div
    .class(cn("flex flex-col gap-4"))
    .children(
      KeyPanel(h, model, openRouterOf(orUndefined(h.queries.keys))),
      Note(h, model.status),
      Note(h, model.error, "error"),
      ModelPanel(h, model.filter, h.queries.models, current),
    );
});

const ConnectionNoDepsInner = ConnectionDef.make({
  init: () => ({ key: "", filter: "", status: "", error: "" }),
  update: {
    UpdatedKey: ($, { text }) => $.evolve({ key: text }),
    SubmittedKey: ($) => {
      const key = $.model.key.trim();
      return key === ""
        ? $.model
        : $.evolve({ key: "", status: "", error: "" }).run(AddKey.make({ key }));
    },
    UpdatedFilter: ($, { text }) => $.evolve({ filter: text }),
    PickedModel: ($, { id }) => {
      const name = orUndefined($.queries.presets)?.active;
      const preset = orUndefined($.queries.preset);
      if (name === undefined || name === null || preset === undefined) return $.model;
      return $.evolve({ status: "", error: "" }).run(SaveModel.make({ name, preset, model: id }));
    },
    SucceededSave: ($, { what }) => $.evolve({ status: what, error: "" }),
    FailedSave: ($, { reason }) => $.evolve({ status: "", error: reason }),
  },
  view,
});

/** The settings tab for the OpenRouter key and the model replies come from. */
export const ConnectionNoDeps = ConnectionNoDepsInner;

export const Connection = ConnectionNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ListKeys.layer,
      ListModels.layer,
      ListPresets.layer,
      ReadPreset.layer,
      AddKey.layer,
      SaveModel.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
