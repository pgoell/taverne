import { Command, Component, Router, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Check, ExternalLink, KeyRound, Server } from "lucide";
import type { Connection_Shown, Keys_Provider, Models_Shown } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { input, Note, Panel, quietButton, saveButton } from "../../../components/ui/Panel.ts";
import { ListKeys } from "../../../queries/settings/connection/ListKeys.ts";
import { ListModels } from "../../../queries/settings/connection/ListModels.ts";
import { ReadConnection } from "../../../queries/settings/connection/ReadConnection.ts";
import { ReadTextConnection } from "../../../queries/settings/connection/ReadTextConnection.ts";
import { orUndefined, SettingsTag } from "../../../queries/tags.ts";
import { openRouterCallbackUrl } from "./openRouterOAuth.ts";
import { TextCompletion } from "./TextCompletion.ts";

export const ConnectionMessage = UiSchema.TaggedEnum({
  PickedProvider: { id: Schema.String },
  UpdatedUrl: { text: Schema.String },
  SubmittedUrl: {},
  UpdatedKey: { text: Schema.String },
  SubmittedKey: {},
  ClickedConnectOpenRouter: {},
  SucceededStartOAuth: { url: Schema.String },
  UpdatedFilter: { text: Schema.String },
  PickedModel: { id: Schema.String },
  SucceededSave: { what: Schema.String },
  FailedSave: { reason: Schema.String },
});
export type ConnectionMessage = typeof ConnectionMessage.Type;

const saved = <A, E, R>(call: Effect.Effect<A, E, R>, what: string) =>
  withReason(call).pipe(
    Effect.match({
      onSuccess: () => ConnectionMessage.SucceededSave({ what }),
      onFailure: (reason) => ConnectionMessage.FailedSave({ reason }),
    }),
  );

class AddKey extends Command.Service<AddKey>()("settings/AddKey", {
  args: { provider: Schema.String, key: Schema.String },
  success: ConnectionMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ provider, key }) =>
        saved(
          taverne.addKey(provider, { payload: { key, label: "taverne" } }),
          "The key is saved.",
        );
    }),
  );
}

class Choose extends Command.Service<Choose>()("settings/ChooseConnection", {
  args: {
    provider: Schema.String,
    model: Schema.optional(Schema.String),
    url: Schema.optional(Schema.String),
    what: Schema.String,
  },
  success: ConnectionMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ provider, model, url, what }) =>
        saved(
          taverne.chooseConnection({
            payload: {
              provider,
              ...(model === undefined ? {} : { model }),
              ...(url === undefined ? {} : { url }),
            },
          }),
          what,
        );
    }),
  );
}

export class StartOpenRouterOAuth extends Command.Service<StartOpenRouterOAuth>()(
  "settings/StartOpenRouterOAuth",
  {
    args: {},
    success: ConnectionMessage,
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () =>
        withReason(
          taverne.startOpenRouterOAuth({
            payload: { callback_url: openRouterCallbackUrl("connection") },
          }),
        ).pipe(
          Effect.match({
            onSuccess: ({ authorize_url }) =>
              ConnectionMessage.SucceededStartOAuth({ url: authorize_url }),
            onFailure: (reason) => ConnectionMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

const ConnectionModel = Schema.Struct({
  key: Schema.String,
  url: Schema.optional(Schema.String),
  filter: Schema.String,
  connecting: Schema.Boolean,
  status: Schema.String,
  error: Schema.String,
});
type ConnectionModel = typeof ConnectionModel.Type;

const ConnectionDef = Html.component({
  name: "Connection",
  model: ConnectionModel,
  message: ConnectionMessage,
  restore: (model) => ({ ...model, key: "", connecting: false }),
  queries: {
    connection: { query: ReadConnection, args: () => ({}) },
    text: { query: ReadTextConnection, args: () => ({}) },
    keys: { query: ListKeys, args: () => ({}) },
    models: {
      query: ListModels,
      args: ({ queries }) => (orUndefined(queries.text)?.selected === true ? undefined : {}),
    },
  },
});

type H = Html.H<ConnectionMessage>;

/** Where each provider hands out keys, and what its keys start with. */
const keyHelp: Record<string, { where: string; looks: string }> = {
  openrouter: { where: "openrouter.ai/keys", looks: "sk-or-…" },
  openai: { where: "platform.openai.com/api-keys", looks: "sk-…" },
  claude: { where: "console.anthropic.com", looks: "sk-ant-…" },
  makersuite: { where: "aistudio.google.com/apikey", looks: "AIza…" },
  mistralai: { where: "console.mistral.ai", looks: "" },
  cohere: { where: "dashboard.cohere.com/api-keys", looks: "" },
  perplexity: { where: "perplexity.ai/settings/api", looks: "pplx-…" },
  groq: { where: "console.groq.com/keys", looks: "gsk_…" },
  deepseek: { where: "platform.deepseek.com/api_keys", looks: "sk-…" },
  xai: { where: "console.x.ai", looks: "xai-…" },
  subq: { where: "console.subq.ai/api-keys", looks: "sk-…" },
};

const nameOf = (connection: Connection_Shown | undefined, id: string) =>
  connection?.providers.find((offered) => offered.id === id)?.name ?? id;

/** Whether a key reaches the provider: one kept here, or one in the server's environment. */
const keyed = (keys: Keys_Provider | undefined | null) =>
  keys?.keys.some((key) => key.active) === true || keys?.origin === "environment";

const keyStatus = (provider: string, keys: Keys_Provider | undefined | null): string => {
  if (keys === undefined) return "Checking…";
  const active = keys?.keys.find((key) => key.active);
  if (keys?.origin === "environment") {
    const envVar = provider === "openrouter" ? "OPENROUTER_API_KEY" : "The server's environment";
    return active !== undefined
      ? `${envVar} overrides the stored key.`
      : `${envVar} holds the key.`;
  }
  const shown = active?.hint.replaceAll("*", "") ?? "";
  if (active !== undefined)
    return shown === "" ? "A key is in use." : `A key ending ${shown} is in use.`;
  if (provider === "custom") return "No key. Most servers on your own machine need none.";
  if (provider === "openrouter")
    return "No key yet. Connect your OpenRouter account or paste a key below.";
  const where = keyHelp[provider]?.where;
  return where === undefined
    ? "No key yet."
    : `No key yet. Make one at ${where} and paste it here.`;
};

const ProviderPanel = (h: H, model: ConnectionModel, connection: Connection_Shown | undefined) =>
  Panel(
    h,
    "Provider",
    "Where replies come from. Each provider keeps its own key and model.",
  ).children(
    h.select
      .class(cn(input, "px-2"))
      .attr("aria-label", "Provider")
      .disabled(connection === undefined)
      .value(connection?.provider ?? "")
      .on("change", ({ value }) => ConnectionMessage.PickedProvider({ id: value }))
      .children(
        ...(connection?.providers ?? []).map((offered) =>
          h.option.attr("value", offered.id).children(offered.name),
        ),
      ),
    connection?.provider === "custom" &&
      h.form
        .class(cn("flex flex-col gap-2 sm:flex-row"))
        .on("submit", ConnectionMessage.SubmittedUrl())
        .children(
          h.input
            .class(cn(input, "font-mono"))
            .attrs({
              type: "url",
              "aria-label": "Server URL",
              placeholder: "http://localhost:5000/v1",
              autocomplete: "off",
            })
            .value(model.url ?? connection.url ?? "")
            .on("input", ({ value }) => ConnectionMessage.UpdatedUrl({ text: value })),
          h.button
            .class(cn(saveButton, "justify-center"))
            .attr("type", "submit")
            .disabled((model.url ?? "").trim() === "")
            .children(Icon(h, Server, "size-4"), "Save URL"),
        ),
  );

const KeyPanel = (
  h: H,
  model: ConnectionModel,
  provider: string,
  name: string,
  keys: Keys_Provider | undefined | null,
) =>
  Panel(h, `${name} key`, `Replies from ${name} are asked with this key.`).children(
    h.p
      .class(cn("flex items-start gap-2 text-sm sm:items-center"))
      .children(
        Icon(h, KeyRound, "mt-0.5 size-4 shrink-0 text-muted-foreground sm:mt-0"),
        keyStatus(provider, keys),
      ),
    provider === "openrouter" &&
      h.div.class(cn("flex flex-wrap items-center gap-3")).children(
        h.button
          .class(cn(saveButton, "w-full justify-center sm:w-auto"))
          .attr("type", "button")
          .disabled(model.connecting)
          .on("click", ConnectionMessage.ClickedConnectOpenRouter())
          .children(
            Icon(h, ExternalLink, "size-4"),
            model.connecting ? "Connecting…" : "Connect with OpenRouter",
          ),
        h.span
          .class(cn("text-xs text-muted-foreground"))
          .children("Signs in on openrouter.ai and saves the key on the server."),
      ),
    h.form
      .class(cn("flex flex-col gap-2 sm:flex-row"))
      .on("submit", ConnectionMessage.SubmittedKey())
      .children(
        h.input
          .class(cn(input, "font-mono"))
          .attrs({
            type: "password",
            "aria-label": `New ${name} key`,
            placeholder: keyHelp[provider]?.looks || "Paste the key",
            autocomplete: "off",
          })
          .value(model.key)
          .on("input", ({ value }) => ConnectionMessage.UpdatedKey({ text: value })),
        h.button
          .class(
            provider === "openrouter"
              ? cn(quietButton, "justify-center border border-border")
              : cn(saveButton, "justify-center"),
          )
          .attr("type", "submit")
          .disabled(model.key.trim() === "")
          .children("Save key"),
      ),
  );

const perMillion = (price: number) =>
  price === 0 ? "" : `$${(price * 1_000_000).toFixed(price * 1_000_000 < 1 ? 2 : 1)}`;

const contextOf = (tokens: number) =>
  tokens === 0
    ? ""
    : tokens >= 1_000_000
      ? `${Math.round(tokens / 100_000) / 10}M`
      : `${Math.round(tokens / 1000)}k`;

const detailsOf = (model: Models_Shown) => {
  const prompt = perMillion(model.prompt_price);
  const completion = perMillion(model.completion_price);
  const prices =
    prompt === "" && completion === ""
      ? ""
      : `${prompt || "free"} in - ${completion || "free"} out`;
  return [contextOf(model.context_length), prices].filter((part) => part !== "").join(" - ");
};

const ModelRow = (h: H, model: Models_Shown, chosen: boolean) => {
  const details = detailsOf(model);
  return h.button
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
        .class(cn("flex min-w-0 flex-1 flex-col gap-0.5 sm:flex-row sm:items-center sm:gap-3"))
        .children(
          h.span
            .class(cn("flex min-w-0 flex-1 flex-col"))
            .children(
              h.span.class(cn("truncate text-sm font-medium")).children(model.name),
              h.span
                .class(cn("truncate font-mono text-xs text-muted-foreground"))
                .children(model.id),
            ),
          details !== "" &&
            h.span
              .class(cn("shrink-0 text-xs text-muted-foreground tabular-nums sm:text-right"))
              .children(details),
        ),
      h.span
        .class(cn("flex size-5 shrink-0 items-center justify-center text-primary"))
        .children(chosen && Icon(h, Check, "size-4")),
    );
};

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
  name: string,
  withKey: boolean,
) => {
  const all = AsyncResult.getOrElse(models, () => []);
  const matched = all.filter(matches(filter));
  const shown = matched.slice(0, 80);
  const typed = filter.trim();
  const offerTyped = typed !== "" && !all.some((model) => model.id === typed);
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
        placeholder:
          all.length === 0 ? "Type a model id…" : `Find among ${all.length} models, or type an id…`,
      })
      .value(filter)
      .on("input", ({ value }) => ConnectionMessage.UpdatedFilter({ text: value })),
    AsyncResult.isFailure(models) &&
      (withKey
        ? Note(
            h,
            `${name} did not list its models. Check the key above, or type a model id.`,
            "error",
          )
        : Note(h, `Add the ${name} key above to see its models, or type a model id.`)),
    offerTyped &&
      h.button
        .class(cn(saveButton, "self-start"))
        .attr("type", "button")
        .on("click", ConnectionMessage.PickedModel({ id: typed }))
        .children(`Use ${typed}`),
    h.div
      .class(cn("-mx-2 flex max-h-[55dvh] flex-col gap-0.5 overflow-y-auto px-2 sm:max-h-[26rem]"))
      .children(
        ...shown.map((model) => ModelRow(h, model, model.id === current)),
        matched.length > shown.length &&
          h.p
            .class(cn("px-3 py-2 text-xs text-muted-foreground"))
            .children(
              `Showing ${shown.length} of ${matched.length} matching models. Filter to narrow down.`,
            ),
      ),
  );
};

const view = ConnectionDef.fragment((h, model: ConnectionModel) => {
  const connection = orUndefined(h.queries.connection);
  const provider = connection?.provider ?? "openrouter";
  const name = nameOf(connection, provider);
  const keys = orUndefined(h.queries.keys);
  const mine =
    keys === undefined ? undefined : (keys.find((entry) => entry.provider === provider) ?? null);
  const current = connection?.model ?? "";
  return h.div
    .class(cn("flex flex-col gap-4"))
    .children(
      TextCompletion(h, { key: "text" }),
      orUndefined(h.queries.text)?.selected !== true &&
        h.div
          .class(cn("flex flex-col gap-4"))
          .children(
            ProviderPanel(h, model, connection),
            KeyPanel(h, model, provider, name, mine),
            Note(h, model.status),
            Note(h, model.error, "error"),
            ModelPanel(h, model.filter, h.queries.models, current, name, keyed(mine)),
          ),
    );
});

const ConnectionNoDepsInner = ConnectionDef.make({
  init: () => ({ key: "", filter: "", connecting: false, status: "", error: "" }),
  update: {
    PickedProvider: ($, { id }) => {
      const connection = orUndefined($.queries.connection);
      return $.evolve({
        key: "",
        filter: "",
        url: undefined,
        connecting: false,
        status: "",
        error: "",
      }).run(
        Choose.make({ provider: id, what: `Replies now come from ${nameOf(connection, id)}.` }),
      );
    },
    UpdatedUrl: ($, { text }) => $.evolve({ url: text }),
    SubmittedUrl: ($) => {
      const url = ($.model.url ?? "").trim();
      return url === ""
        ? $.model
        : $.evolve({ status: "", error: "" }).run(
            Choose.make({ provider: "custom", url, what: "The server URL is saved." }),
          );
    },
    UpdatedKey: ($, { text }) => $.evolve({ key: text }),
    SubmittedKey: ($) => {
      const key = $.model.key.trim();
      const provider = orUndefined($.queries.connection)?.provider ?? "openrouter";
      return key === ""
        ? $.model
        : $.evolve({ key: "", status: "", error: "" }).run(AddKey.make({ provider, key }));
    },
    ClickedConnectOpenRouter: ($) =>
      $.model.connecting
        ? $.model
        : $.evolve({ connecting: true, status: "", error: "" }).run(StartOpenRouterOAuth.make({})),
    SucceededStartOAuth: ($, { url }) =>
      $.run(Router.Load.make({ href: url }).pipe(Command.asNoop)),
    UpdatedFilter: ($, { text }) => $.evolve({ filter: text }),
    PickedModel: ($, { id }) => {
      const provider = orUndefined($.queries.connection)?.provider ?? "openrouter";
      return $.evolve({ status: "", error: "" }).run(
        Choose.make({ provider, model: id, what: `Replies now come from ${id}.` }),
      );
    },
    SucceededSave: ($, { what }) => $.evolve({ connecting: false, status: what, error: "" }),
    FailedSave: ($, { reason }) => $.evolve({ connecting: false, status: "", error: reason }),
  },
  view,
});

/** The settings tab for the provider replies come from, its key and its model. */
export const ConnectionNoDeps = ConnectionNoDepsInner;

export const Connection = ConnectionNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ReadConnection.layer,
      ReadTextConnection.layer,
      ListKeys.layer,
      ListModels.layer,
      AddKey.layer,
      Choose.layer,
      StartOpenRouterOAuth.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
