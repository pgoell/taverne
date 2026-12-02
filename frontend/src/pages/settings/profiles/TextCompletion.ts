import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Server } from "lucide";
import { Text_Chosen, type Text_Picked, type Text_Shown } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { input, Note, Panel, Switch, saveButton } from "../../../components/ui/Panel.ts";
import { ReadTextConnection } from "../../../queries/settings/connection/ReadTextConnection.ts";
import { SettingsTag } from "../../../queries/tags.ts";

const TextCompletionMessage = UiSchema.TaggedEnum({
  PickedChatCompletion: {},
  PickedTextCompletion: {},
  PickedKind: { id: Schema.String },
  UpdatedUrl: { text: Schema.String },
  SubmittedUrl: {},
  UpdatedModel: { text: Schema.String },
  SubmittedModel: {},
  ToggledInstruct: { on: Schema.Boolean },
  PickedInstruct: { name: Schema.String },
  PickedContext: { name: Schema.String },
  ToggledSysprompt: { on: Schema.Boolean },
  PickedSysprompt: { name: Schema.String },
  PickedPreset: { name: Schema.String },
  SucceededSave: { what: Schema.String },
  FailedSave: { reason: Schema.String },
});
type TextCompletionMessage = typeof TextCompletionMessage.Type;

class ChooseText extends Command.Service<ChooseText>()("settings/ChooseTextConnection", {
  args: { change: Text_Chosen, what: Schema.String },
  success: TextCompletionMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ change, what }) =>
        withReason(taverne.chooseTextConnection({ payload: change })).pipe(
          Effect.match({
            onSuccess: () => TextCompletionMessage.SucceededSave({ what }),
            onFailure: (reason) => TextCompletionMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

const TextCompletionModel = Schema.Struct({
  url: Schema.optional(Schema.String),
  model: Schema.optional(Schema.String),
  status: Schema.String,
  error: Schema.String,
});
type TextCompletionModel = typeof TextCompletionModel.Type;

const TextCompletionDef = Html.component({
  name: "TextCompletion",
  model: TextCompletionModel,
  message: TextCompletionMessage,
  queries: { text: { query: ReadTextConnection, args: () => ({}) } },
});

type H = Html.H<TextCompletionMessage>;

/** What each server wants in place of an address: OpenRouter is reached as the provider is. */
const needsUrl = (kind: string) => kind !== "openrouter";

/** The server types to offer: those taverne can ask, and the folder's own where it is another. */
const kindsOf = (text: Text_Shown) =>
  text.kinds.some((offered) => offered.id === text.kind)
    ? text.kinds
    : [...text.kinds, { id: text.kind, name: `${text.kind} (taverne cannot ask it yet)` }];

const nameOf = (text: Text_Shown | undefined, kind: string) =>
  text?.kinds.find((offered) => offered.id === kind)?.name ?? kind;

const Choice = (h: H, label: string, chosen: boolean, message: TextCompletionMessage) =>
  h.button
    .class(
      cn(
        "h-9 flex-1 rounded-md border border-border px-3 text-sm transition-colors hover:bg-accent",
        chosen && "border-primary/60 bg-primary/15 font-semibold text-foreground",
      ),
    )
    .attrs({ type: "button", "aria-pressed": chosen ? "true" : "false" })
    .on("click", message)
    .children(label);

/** A control with a small label above it, for one the label cannot wrap. */
const Field = (h: H, label: string) =>
  h.div
    .class(cn("flex flex-col gap-1.5 text-sm"))
    .children(h.span.class(cn("text-muted-foreground")).children(label));

/** A text box and the button that saves it, side by side once there is room. */
const Saved = (h: H, submitted: TextCompletionMessage) =>
  h.form.class(cn("flex flex-col gap-2 sm:flex-row")).on("submit", submitted);

const ServerPanel = (h: H, model: TextCompletionModel, text: Text_Shown) =>
  Panel(
    h,
    "Text completion server",
    "The server that finishes the prompt. taverne sends one string and reads the completion back.",
  ).children(
    Field(h, "Server").children(
      h.select
        .class(cn(input, "px-2"))
        .attr("aria-label", "Server type")
        .value(text.kind)
        .on("change", ({ value }) => TextCompletionMessage.PickedKind({ id: value }))
        .children(
          ...kindsOf(text).map((offered) =>
            h.option.attr("value", offered.id).children(offered.name),
          ),
        ),
    ),
    needsUrl(text.kind)
      ? Field(h, "Address").children(
          Saved(h, TextCompletionMessage.SubmittedUrl()).children(
            h.input
              .class(cn(input, "font-mono"))
              .attrs({
                type: "url",
                "aria-label": "Server URL",
                placeholder: "http://127.0.0.1:8080",
                autocomplete: "off",
              })
              .value(model.url ?? text.url ?? "")
              .on("input", ({ value }) => TextCompletionMessage.UpdatedUrl({ text: value })),
            h.button
              .class(cn(saveButton, "self-start"))
              .attr("type", "submit")
              .disabled((model.url ?? text.url ?? "").trim() === "")
              .children(Icon(h, Server, "size-4"), "Save URL"),
          ),
        )
      : Note(h, "OpenRouter is reached at its own address, with the key from Profiles & keys."),
    Field(h, "Model").children(
      Saved(h, TextCompletionMessage.SubmittedModel()).children(
        h.input
          .class(cn(input, "font-mono"))
          .attrs({
            "aria-label": "Model",
            placeholder: needsUrl(text.kind) ? "the one the server loaded" : "a model id",
            autocomplete: "off",
          })
          .value(model.model ?? text.model ?? "")
          .on("input", ({ value }) => TextCompletionMessage.UpdatedModel({ text: value })),
        h.button.class(cn(saveButton, "self-start")).attr("type", "submit").children("Save model"),
      ),
    ),
  );

const Picker = (
  h: H,
  label: string,
  held: Text_Picked,
  picked: (name: string) => TextCompletionMessage,
) => {
  const current = held.name ?? "";
  const names =
    current !== "" && !held.names.includes(current) ? [current, ...held.names] : held.names;
  return h.label.class(cn("flex flex-col gap-1.5 text-sm")).children(
    h.span.class(cn("text-muted-foreground")).children(label),
    h.select
      .class(cn(input, "px-2"))
      .disabled(names.length === 0)
      .value(current)
      .on("change", ({ value }) => picked(value))
      .children(
        current === "" && h.option.attr("value", "").children("Pick one"),
        ...names.map((name) => h.option.attr("value", name).children(name)),
      ),
  );
};

/** A switch with its name and a line on what it does now. */
const Toggle = (h: H, on: boolean, label: string, says: string, message: TextCompletionMessage) =>
  h.div
    .class(cn("flex items-center gap-4"))
    .children(
      Switch(h, on, label, message),
      h.div.children(
        h.div.class(cn("text-sm font-medium")).children(label),
        h.p.class(cn("text-sm text-muted-foreground")).children(says),
      ),
    );

const FormatPanel = (h: H, text: Text_Shown) =>
  Panel(
    h,
    "Prompt format",
    "How the chat is laid out for the model, as SillyTavern's Advanced Formatting sets it.",
  ).children(
    Toggle(
      h,
      text.instruct_on,
      "Instruct mode",
      text.instruct_on
        ? "Each message is wrapped in the instruct template's sequences."
        : "The chat goes to the model as plain lines of dialogue.",
      TextCompletionMessage.ToggledInstruct({ on: !text.instruct_on }),
    ),
    Picker(h, "Instruct template", text.instruct, (name) =>
      TextCompletionMessage.PickedInstruct({ name }),
    ),
    Picker(h, "Context template", text.context, (name) =>
      TextCompletionMessage.PickedContext({ name }),
    ),
    Toggle(
      h,
      text.sysprompt_on,
      "System prompt",
      text.sysprompt_on
        ? "The prompt opens with it, unless the character brings its own."
        : "The prompt opens with the character alone.",
      TextCompletionMessage.ToggledSysprompt({ on: !text.sysprompt_on }),
    ),
    Picker(h, "System prompt template", text.sysprompt, (name) =>
      TextCompletionMessage.PickedSysprompt({ name }),
    ),
    text.instruct.names.length === 0 &&
      text.context.names.length === 0 &&
      text.sysprompt.names.length === 0 &&
      Note(
        h,
        "This data folder holds no templates yet. SillyTavern keeps them in its instruct, context and sysprompt folders.",
      ),
  );

const SamplerPanel = (h: H, text: Text_Shown) =>
  Panel(
    h,
    "Samplers",
    "Temperature, repetition and the rest, as SillyTavern's text completion presets hold them.",
  ).children(
    Picker(h, "Preset", text.preset, (name) => TextCompletionMessage.PickedPreset({ name })),
    text.preset.names.length === 0 &&
      Note(
        h,
        "This data folder holds no presets yet. SillyTavern keeps them in its TextGen Settings folder.",
      ),
  );

const view = TextCompletionDef.fragment((h, model: TextCompletionModel) => {
  const text = AsyncResult.getOrElse(h.queries.text, () => undefined);
  const selected = text?.selected === true;
  return h.div
    .class(cn("flex flex-col gap-4"))
    .children(
      Panel(
        h,
        "Replies come from",
        "A chat completion provider, or a text completion server.",
      ).children(
        h.div
          .class(cn("flex gap-2"))
          .children(
            Choice(h, "Chat completion", !selected, TextCompletionMessage.PickedChatCompletion()),
            Choice(h, "Text completion", selected, TextCompletionMessage.PickedTextCompletion()),
          ),
        Note(h, model.status),
        Note(h, model.error, "error"),
      ),
      selected && text !== undefined && ServerPanel(h, model, text),
      selected && text !== undefined && SamplerPanel(h, text),
      selected && text !== undefined && FormatPanel(h, text),
    );
});

const TextCompletionNoDepsInner = TextCompletionDef.make({
  init: () => ({ status: "", error: "" }),
  update: {
    PickedChatCompletion: ($) =>
      $.evolve({ status: "", error: "" }).run(
        ChooseText.make({
          change: { selected: false },
          what: "Replies come from the chat completion provider.",
        }),
      ),
    PickedTextCompletion: ($) =>
      $.evolve({ status: "", error: "" }).run(
        ChooseText.make({
          change: { selected: true },
          what: "Replies come from the text completion server.",
        }),
      ),
    PickedKind: ($, { id }) =>
      $.evolve({ url: undefined, model: undefined, status: "", error: "" }).run(
        ChooseText.make({
          change: { kind: id },
          what: `The server is a ${nameOf(
            AsyncResult.getOrElse($.queries.text, () => undefined),
            id,
          )}.`,
        }),
      ),
    UpdatedUrl: ($, { text }) => $.evolve({ url: text }),
    SubmittedUrl: ($) => {
      const held = AsyncResult.getOrElse($.queries.text, () => undefined);
      const url = ($.model.url ?? held?.url ?? "").trim();
      return url === ""
        ? $.model
        : $.evolve({ status: "", error: "" }).run(
            ChooseText.make({ change: { url }, what: "The server URL is saved." }),
          );
    },
    UpdatedModel: ($, { text }) => $.evolve({ model: text }),
    SubmittedModel: ($) => {
      const held = AsyncResult.getOrElse($.queries.text, () => undefined);
      const model = ($.model.model ?? held?.model ?? "").trim();
      return $.evolve({ status: "", error: "" }).run(
        ChooseText.make({
          change: { model },
          what: model === "" ? "The server picks the model." : `The model is ${model}.`,
        }),
      );
    },
    ToggledInstruct: ($, { on }) =>
      $.evolve({ status: "", error: "" }).run(
        ChooseText.make({
          change: { instruct_on: on },
          what: on ? "Instruct mode is on." : "Instruct mode is off.",
        }),
      ),
    PickedInstruct: ($, { name }) =>
      name === ""
        ? $.model
        : $.evolve({ status: "", error: "" }).run(
            ChooseText.make({
              change: { instruct: name },
              what: `The instruct template is ${name}.`,
            }),
          ),
    PickedContext: ($, { name }) =>
      name === ""
        ? $.model
        : $.evolve({ status: "", error: "" }).run(
            ChooseText.make({
              change: { context: name },
              what: `The context template is ${name}.`,
            }),
          ),
    ToggledSysprompt: ($, { on }) =>
      $.evolve({ status: "", error: "" }).run(
        ChooseText.make({
          change: { sysprompt_on: on },
          what: on ? "The system prompt is on." : "The system prompt is off.",
        }),
      ),
    PickedSysprompt: ($, { name }) =>
      name === ""
        ? $.model
        : $.evolve({ status: "", error: "" }).run(
            ChooseText.make({
              change: { sysprompt: name },
              what: `The system prompt is ${name}.`,
            }),
          ),
    PickedPreset: ($, { name }) =>
      name === ""
        ? $.model
        : $.evolve({ status: "", error: "" }).run(
            ChooseText.make({
              change: { preset: name },
              what: `The samplers come from ${name}.`,
            }),
          ),
    SucceededSave: ($, { what }) => $.evolve({ status: what, error: "" }),
    FailedSave: ($, { reason }) => $.evolve({ status: "", error: reason }),
  },
  view,
});

/** The panels for the text completion server replies come from, and its prompt format. */
export const TextCompletionNoDeps = TextCompletionNoDepsInner;

export const TextCompletion = TextCompletionNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ReadTextConnection.layer, ChooseText.layer).pipe(Layer.provide(Taverne.layer())),
  ),
);
