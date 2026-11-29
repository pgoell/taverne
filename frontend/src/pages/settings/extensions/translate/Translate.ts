import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Languages, Trash2 } from "lucide";
import { type Translate_Keys, Translate_Settings } from "../../../../api/generated.ts";
import { Taverne, withReason } from "../../../../api/Taverne.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import {
  ReadTranslateKeys,
  ReadTranslateSettings,
} from "../../../../queries/extensions/translate.ts";
import { SettingsTag } from "../../../../queries/tags.ts";
import { input, Note, Panel, quietButton, saveButton } from "../../Panel.ts";
import { languages } from "./languages.ts";

/** The settings this panel sets, by the names SillyTavern gives them. */
const Setting = Schema.Literals([
  "provider",
  "target_language",
  "internal_language",
  "auto_mode",
  "deepl_endpoint",
]);
type Setting = typeof Setting.Type;

const TranslateMessage = UiSchema.TaggedEnum({
  PickedSetting: { key: Setting, value: Schema.String },
  UpdatedSecret: { secret: Schema.String, text: Schema.String },
  SubmittedSecret: { secret: Schema.String },
  ClickedClearSecret: { secret: Schema.String },
  UpdatedTrial: { text: Schema.String },
  SubmittedTrial: {},
  SucceededSave: { what: Schema.String },
  SucceededTrial: { text: Schema.String },
  FailedSave: { reason: Schema.String },
});
type TranslateMessage = typeof TranslateMessage.Type;

const saved = <A, E, R>(call: Effect.Effect<A, E, R>, what: string) =>
  withReason(call).pipe(
    Effect.match({
      onSuccess: () => TranslateMessage.SucceededSave({ what }),
      onFailure: (reason) => TranslateMessage.FailedSave({ reason }),
    }),
  );

class ChangeTranslateSettings extends Command.Service<ChangeTranslateSettings>()(
  "translate/ChangeTranslateSettings",
  {
    args: { changed: Translate_Settings },
    success: TranslateMessage,
    invalidates: () => [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ changed }) =>
        saved(taverne.changeTranslateSettings({ payload: changed }), "Saved.");
    }),
  );
}

class SetTranslateKey extends Command.Service<SetTranslateKey>()("translate/SetTranslateKey", {
  args: { secret: Schema.String, value: Schema.String },
  success: TranslateMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ secret, value }) =>
        saved(taverne.setTranslateKey(secret, { payload: { value } }), "Saved on the server.");
    }),
  );
}

class ClearTranslateKey extends Command.Service<ClearTranslateKey>()(
  "translate/ClearTranslateKey",
  { args: { secret: Schema.String }, success: TranslateMessage, invalidates: () => [SettingsTag] },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ secret }) => saved(taverne.clearTranslateKey(secret, undefined), "Taken out.");
    }),
  );
}

class TryTranslate extends Command.Service<TryTranslate>()("translate/TryTranslate", {
  args: { text: Schema.String },
  success: TranslateMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ text }) =>
        withReason(taverne.translateText({ payload: { text } })).pipe(
          Effect.match({
            onSuccess: ({ text }) => TranslateMessage.SucceededTrial({ text }),
            onFailure: (reason) => TranslateMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

const TranslateModel = Schema.Struct({
  secrets: Schema.Record(Schema.String, Schema.String),
  trial: Schema.String,
  shown: Schema.String,
  status: Schema.String,
  error: Schema.String,
});
type TranslateModel = typeof TranslateModel.Type;

const orUndefined = <A, E>(result: AsyncResult.AsyncResult<A, E>): A | undefined =>
  AsyncResult.getOrElse(result, () => undefined);

const TranslateDef = Html.component({
  name: "Translate",
  model: TranslateModel,
  message: TranslateMessage,
  queries: {
    settings: { query: ReadTranslateSettings, args: () => ({}) },
    keys: { query: ReadTranslateKeys, args: () => ({}) },
  },
  restore: (model) => ({ ...model, secrets: {}, status: "", error: "" }),
});

type H = Html.H<TranslateMessage>;

const providers = [
  { value: "google", name: "Google (no key needed)" },
  { value: "libre", name: "LibreTranslate (your own server)" },
  { value: "deepl", name: "DeepL" },
];

const modes = [
  { value: "none", name: "Only when I ask" },
  { value: "responses", name: "Every reply" },
  { value: "inputs", name: "What I send" },
  { value: "both", name: "Replies and what I send" },
];

const endpoints = [
  { value: "free", name: "Free" },
  { value: "pro", name: "Pro" },
];

const only = (key: Setting, value: string): Translate_Settings => ({ [key]: value });

const held = (settings: Translate_Settings | undefined, key: Setting, fallback: string) => {
  const value = settings?.[key];
  return typeof value === "string" ? value : fallback;
};

const Choice = (
  h: H,
  options: {
    readonly label: string;
    readonly key: Setting;
    readonly value: string;
    readonly choices: ReadonlyArray<{ readonly value: string; readonly name: string }>;
  },
) =>
  h.label.class(cn("flex min-w-0 flex-1 basis-56 flex-col gap-1.5")).children(
    h.span.class(cn("text-sm font-medium")).children(options.label),
    h.select
      .class(cn(input, "px-2"))
      .value(options.value)
      .on("change", ({ value }) => TranslateMessage.PickedSetting({ key: options.key, value }))
      .children(
        ...options.choices.map((choice) =>
          h.option.attr("value", choice.value).children(choice.name),
        ),
      ),
  );

const tongues = languages.map(({ code, name }) => ({ value: code, name }));

const SecretRow = (
  h: H,
  options: {
    readonly label: string;
    readonly secret: string;
    readonly hint: string;
    readonly placeholder: string;
    readonly secretive: boolean;
    readonly draft: string;
    readonly stored: string | null | undefined;
  },
) =>
  h.div.class(cn("flex flex-col gap-1.5")).children(
    h.span.class(cn("text-sm font-medium")).children(options.label),
    h.form
      .class(cn("flex flex-wrap gap-2"))
      .on("submit", TranslateMessage.SubmittedSecret({ secret: options.secret }))
      .children(
        h.input
          .class(cn(input, "min-w-0 flex-1 basis-48 font-mono"))
          .attrs({
            type: options.secretive ? "password" : "text",
            "aria-label": options.label,
            placeholder: options.placeholder,
            autocomplete: "off",
          })
          .value(options.draft)
          .on("input", ({ value }) =>
            TranslateMessage.UpdatedSecret({ secret: options.secret, text: value }),
          ),
        h.button
          .class(saveButton)
          .attr("type", "submit")
          .disabled(options.draft.trim() === "")
          .children("Save"),
        options.stored !== null &&
          options.stored !== undefined &&
          h.button
            .class(cn(quietButton, "hover:text-destructive"))
            .attrs({ type: "button", "aria-label": `Take out the ${options.label}` })
            .on("click", TranslateMessage.ClickedClearSecret({ secret: options.secret }))
            .children(Icon(h, Trash2, "size-4")),
      ),
    h.p
      .class(cn("text-xs text-muted-foreground"))
      .children(
        options.stored === null || options.stored === undefined
          ? options.hint
          : `Set on the server: ${options.stored}`,
      ),
  );

const DeepLPanel = (
  h: H,
  model: TranslateModel,
  settings: Translate_Settings | undefined,
  keys: Translate_Keys | undefined,
) =>
  Panel(h, "DeepL", "The key stays on the server and no answer carries it back.").children(
    Choice(h, {
      label: "Which API",
      key: "deepl_endpoint",
      value: held(settings, "deepl_endpoint", "free"),
      choices: endpoints,
    }),
    SecretRow(h, {
      label: "DeepL key",
      secret: "deepl",
      hint: "Make one at deepl.com/pro-api and paste it here.",
      placeholder: "00000000-0000-…",
      secretive: true,
      draft: model.secrets.deepl ?? "",
      stored: keys?.deepl,
    }),
  );

const LibrePanel = (h: H, model: TranslateModel, keys: Translate_Keys | undefined) =>
  Panel(
    h,
    "LibreTranslate",
    "Your own server translates, so nothing leaves the machines you run.",
  ).children(
    SecretRow(h, {
      label: "Server URL",
      secret: "libre_url",
      hint: "The whole address of its translate endpoint.",
      placeholder: "http://127.0.0.1:5000/translate",
      secretive: false,
      draft: model.secrets.libre_url ?? "",
      stored: keys?.libre_url,
    }),
    SecretRow(h, {
      label: "Key, if the server asks for one",
      secret: "libre",
      hint: "A server of your own usually asks for none.",
      placeholder: "optional",
      secretive: true,
      draft: model.secrets.libre ?? "",
      stored: keys?.libre,
    }),
  );

const TrialPanel = (h: H, model: TranslateModel) =>
  Panel(h, "Try it", "Translates a line with the settings above, so you see it work.").children(
    h.form
      .class(cn("flex flex-wrap gap-2"))
      .on("submit", TranslateMessage.SubmittedTrial())
      .children(
        h.input
          .class(cn(input, "min-w-0 flex-1 basis-48"))
          .attrs({ type: "text", "aria-label": "A line to translate", placeholder: "Hello there" })
          .value(model.trial)
          .on("input", ({ value }) => TranslateMessage.UpdatedTrial({ text: value })),
        h.button
          .class(saveButton)
          .attr("type", "submit")
          .disabled(model.trial.trim() === "")
          .children(Icon(h, Languages, "size-4"), "Translate"),
      ),
    model.shown !== "" &&
      h.p
        .class(cn("rounded-md border border-border bg-input px-3 py-2 text-sm"))
        .attr("role", "status")
        .children(model.shown),
  );

const view = TranslateDef.fragment((h, model: TranslateModel) => {
  const settings = orUndefined(h.queries.settings);
  const keys = orUndefined(h.queries.keys);
  const provider = held(settings, "provider", "google");
  const known = providers.some((one) => one.value === provider);
  return h.div.class(cn("flex flex-col gap-4")).children(
    Panel(
      h,
      "Translation",
      "A message's menu translates it, and auto mode does it for you.",
    ).children(
      h.div.class(cn("flex flex-wrap gap-4")).children(
        Choice(h, {
          label: "Who translates",
          key: "provider",
          value: provider,
          choices: known ? providers : [...providers, { value: provider, name: provider }],
        }),
        Choice(h, {
          label: "Translate on its own",
          key: "auto_mode",
          value: held(settings, "auto_mode", "none"),
          choices: modes,
        }),
      ),
      h.div.class(cn("flex flex-wrap gap-4")).children(
        Choice(h, {
          label: "Into this language",
          key: "target_language",
          value: held(settings, "target_language", "en"),
          choices: tongues,
        }),
        Choice(h, {
          label: "What I send, into",
          key: "internal_language",
          value: held(settings, "internal_language", "en"),
          choices: tongues,
        }),
      ),
      !known &&
        Note(
          h,
          `taverne does not translate with ${provider} yet, so the setting stays as SillyTavern left it.`,
        ),
    ),
    provider === "deepl" && DeepLPanel(h, model, settings, keys),
    provider === "libre" && LibrePanel(h, model, keys),
    TrialPanel(h, model),
    Note(h, model.status),
    Note(h, model.error, "error"),
  );
});

const TranslateNoDepsInner = TranslateDef.make({
  init: () => ({ secrets: {}, trial: "", shown: "", status: "", error: "" }),
  update: {
    PickedSetting: ($, { key, value }) =>
      $.evolve({ status: "", error: "" }).run(
        ChangeTranslateSettings.make({ changed: only(key, value) }),
      ),
    UpdatedSecret: ($, { secret, text }) =>
      $.evolve({ secrets: (held) => ({ ...held, [secret]: text }), status: "" }),
    SubmittedSecret: ($, { secret }) => {
      const value = ($.model.secrets[secret] ?? "").trim();
      return value === ""
        ? $.model
        : $.evolve({
            secrets: (held) => ({ ...held, [secret]: "" }),
            status: "",
            error: "",
          }).run(SetTranslateKey.make({ secret, value }));
    },
    ClickedClearSecret: ($, { secret }) =>
      $.evolve({ status: "", error: "" }).run(ClearTranslateKey.make({ secret })),
    UpdatedTrial: ($, { text }) => $.evolve({ trial: text }),
    SubmittedTrial: ($) => {
      const text = $.model.trial.trim();
      return text === ""
        ? $.model
        : $.evolve({ shown: "", status: "", error: "" }).run(TryTranslate.make({ text }));
    },
    SucceededSave: ($, { what }) => $.evolve({ status: what, error: "" }),
    SucceededTrial: ($, { text }) => $.evolve({ shown: text, status: "", error: "" }),
    FailedSave: ($, { reason }) => $.evolve({ status: "", error: reason }),
  },
  view,
});

/** The settings tab for translation: who translates, into what, and the keys. */
export const TranslateNoDeps = TranslateNoDepsInner;

export const Translate = TranslateNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ReadTranslateSettings.layer,
      ReadTranslateKeys.layer,
      ChangeTranslateSettings.layer,
      SetTranslateKey.layer,
      ClearTranslateKey.layer,
      TryTranslate.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
