import { Command, Component, Router, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { ExternalLink, KeyRound, Trash2 } from "lucide";
import type { Keys_Listed, Keys_Provider } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { input, Note, Panel, quietButton, saveButton } from "../../../components/ui/Panel.ts";
import { ListKeys } from "../../../queries/settings/connection/ListKeys.ts";
import { SettingsTag } from "../../../queries/tags.ts";
import { openRouterCallbackUrl } from "./openRouterOAuth.ts";

export const KeysMessage = UiSchema.TaggedEnum({
  PickedProvider: { provider: Schema.String },
  UpdatedLabel: { text: Schema.String },
  UpdatedKey: { text: Schema.String },
  SubmittedKey: {},
  ClickedConnectOpenRouter: {},
  SucceededStartOAuth: { url: Schema.String },
  ClickedUse: { provider: Schema.String, id: Schema.String },
  ClickedRemove: { provider: Schema.String, id: Schema.String },
  ClickedConfirmRemove: { provider: Schema.String, id: Schema.String },
  ClickedKeepKey: {},
  SucceededChangeKeys: { what: Schema.String },
  FailedChangeKeys: { reason: Schema.String },
});
export type KeysMessage = typeof KeysMessage.Type;

const Change = Schema.Union([
  Schema.TaggedStruct("Add", { provider: Schema.String, key: Schema.String, label: Schema.String }),
  Schema.TaggedStruct("Use", { provider: Schema.String, id: Schema.String }),
  Schema.TaggedStruct("Remove", { provider: Schema.String, id: Schema.String }),
]);

const names: Readonly<Record<string, string>> = {
  openrouter: "OpenRouter",
  openai: "OpenAI",
  claude: "Anthropic Claude",
  makersuite: "Google AI Studio",
  mistralai: "Mistral",
  cohere: "Cohere",
  perplexity: "Perplexity",
  groq: "Groq",
  deepseek: "DeepSeek",
  xai: "xAI",
  subq: "SubQ",
  custom: "Custom (OpenAI-compatible)",
  vllm: "vLLM",
  novel: "NovelAI",
  horde: "AI Horde",
};

const nameOf = (provider: string) => names[provider] ?? provider;

class ChangeKeys extends Command.Service<ChangeKeys>()("settings/ChangeKeys", {
  args: { change: Change },
  success: KeysMessage,
  mode: "queue",
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ change }) => {
        const call: Effect.Effect<string, string> =
          change._tag === "Add"
            ? withReason(
                Effect.as(
                  taverne.addKey(change.provider, {
                    payload: { key: change.key, label: change.label },
                  }),
                  `The ${nameOf(change.provider)} key is saved and in use.`,
                ),
              )
            : change._tag === "Use"
              ? withReason(
                  Effect.as(
                    taverne.pickKey(change.provider, change.id, undefined),
                    `${nameOf(change.provider)} now uses that key.`,
                  ),
                )
              : withReason(
                  Effect.as(
                    taverne.removeKey(change.provider, change.id, undefined),
                    "The key is removed.",
                  ),
                );
        return call.pipe(
          Effect.match({
            onSuccess: (what) => KeysMessage.SucceededChangeKeys({ what }),
            onFailure: (reason) => KeysMessage.FailedChangeKeys({ reason }),
          }),
        );
      };
    }),
  );
}

export class ConnectOpenRouter extends Command.Service<ConnectOpenRouter>()(
  "settings/ConnectOpenRouter",
  {
    args: { label: Schema.optional(Schema.String) },
    success: KeysMessage,
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ label }) =>
        withReason(
          taverne.startOpenRouterOAuth({
            payload: {
              callback_url: openRouterCallbackUrl("profiles"),
              ...(label === undefined ? {} : { label }),
            },
          }),
        ).pipe(
          Effect.match({
            onSuccess: ({ authorize_url }) =>
              KeysMessage.SucceededStartOAuth({ url: authorize_url }),
            onFailure: (reason) => KeysMessage.FailedChangeKeys({ reason }),
          }),
        );
    }),
  );
}

const KeysModel = Schema.Struct({
  provider: Schema.String,
  label: Schema.String,
  key: Schema.String,
  connecting: Schema.Boolean,
  removing: Schema.String,
  status: Schema.String,
  error: Schema.String,
});
type KeysModel = typeof KeysModel.Type;

const KeysDef = Html.component({
  name: "Keys",
  model: KeysModel,
  message: KeysMessage,
  queries: { keys: { query: ListKeys, args: () => ({}) } },
  restore: (model) => ({ ...model, key: "", connecting: false }),
});

type H = Html.H<KeysMessage>;

const tiny = cn(quietButton, "h-9 px-2.5 text-xs sm:h-8");

const KeyRow = (h: H, provider: string, key: Keys_Listed, removing: boolean) =>
  h.div
    .class(
      cn("flex flex-wrap items-center gap-x-3 gap-y-1.5 rounded-md px-2 py-1.5 hover:bg-accent/50"),
    )
    .children(
      h.span
        .class(cn("flex min-w-0 flex-1 basis-40 flex-col"))
        .children(
          h.span
            .class(cn("truncate text-sm"))
            .children(key.label === "" ? "Unnamed key" : key.label),
          h.span.class(cn("truncate font-mono text-xs text-muted-foreground")).children(key.hint),
        ),
      key.active
        ? h.span
            .class(cn("rounded-full bg-primary/15 px-2 py-0.5 text-xs text-primary"))
            .children("In use")
        : h.button
            .class(tiny)
            .attr("type", "button")
            .on("click", KeysMessage.ClickedUse({ provider, id: key.id }))
            .children("Use"),
      removing
        ? h.span.class(cn("flex items-center gap-1")).children(
            h.button
              .class(cn(tiny, "text-destructive hover:text-destructive"))
              .attr("type", "button")
              .on("click", KeysMessage.ClickedConfirmRemove({ provider, id: key.id }))
              .children("Remove"),
            h.button
              .class(tiny)
              .attr("type", "button")
              .on("click", KeysMessage.ClickedKeepKey())
              .children("Keep"),
          )
        : h.button
            .class(cn(tiny, "hover:text-destructive"))
            .attrs({
              type: "button",
              "aria-label": `Remove ${key.label || key.hint}`,
              title: "Remove",
            })
            .on("click", KeysMessage.ClickedRemove({ provider, id: key.id }))
            .children(Icon(h, Trash2, "size-3.5")),
    );

const ProviderBlock = (h: H, provider: Keys_Provider, removing: string) =>
  h.div
    .class(cn("flex flex-col gap-1 rounded-lg border border-border bg-black/15 p-2"))
    .children(
      h.p
        .class(cn("flex flex-wrap items-center gap-x-2 gap-y-0.5 px-2 pt-1 text-sm font-semibold"))
        .children(
          Icon(h, KeyRound, "size-4 text-muted-foreground"),
          nameOf(provider.provider),
          provider.origin === "environment" &&
            h.span
              .class(cn("text-xs font-normal text-muted-foreground"))
              .children("- the server's environment overrides these"),
        ),
      ...provider.keys.map((key) =>
        KeyRow(h, provider.provider, key, removing === `${provider.provider}/${key.id}`),
      ),
    );

const view = KeysDef.fragment((h, model: KeysModel) => {
  const providers = AsyncResult.getOrElse(h.queries.keys, () => []);
  const kept = providers.filter(
    (provider) => provider.keys.length > 0 || provider.origin === "environment",
  );
  return Panel(
    h,
    "API keys",
    "Every key taverne keeps, per provider. Replies use the key of the provider picked under Connection; the others are kept for profiles and SillyTavern.",
  ).children(
    AsyncResult.isFailure(h.queries.keys)
      ? Note(h, "The keys did not load.", "error")
      : kept.length === 0
        ? Note(h, AsyncResult.isSuccess(h.queries.keys) ? "No keys yet." : "Loading…")
        : h.div
            .class(cn("flex flex-col gap-2"))
            .children(...kept.map((provider) => ProviderBlock(h, provider, model.removing))),
    h.form
      .class(cn("grid gap-2 sm:grid-cols-[11rem_1fr]"))
      .on("submit", KeysMessage.SubmittedKey())
      .children(
        h.select
          .class(cn(input, "px-2"))
          .attr("aria-label", "Provider")
          .value(model.provider)
          .on("change", ({ value }) => KeysMessage.PickedProvider({ provider: value }))
          .children(
            ...(providers.length > 0
              ? providers.map(({ provider }) => provider)
              : ["openrouter"]
            ).map((provider) => h.option.attr("value", provider).children(nameOf(provider))),
          ),
        h.input
          .class(input)
          .attrs({ "aria-label": "Label", placeholder: "Label, such as Work or Free tier" })
          .value(model.label)
          .on("input", ({ value }) => KeysMessage.UpdatedLabel({ text: value })),
        h.input
          .class(cn(input, "font-mono sm:col-span-2"))
          .attrs({
            type: "password",
            "aria-label": "Key",
            placeholder: "Paste the key",
            autocomplete: "off",
          })
          .value(model.key)
          .on("input", ({ value }) => KeysMessage.UpdatedKey({ text: value })),
        h.div.class(cn("flex flex-wrap items-center justify-end gap-3 sm:col-span-2")).children(
          Note(h, model.error, "error"),
          Note(h, model.status),
          model.provider === "openrouter" &&
            h.button
              .class(cn(quietButton, "border border-border text-foreground"))
              .attr("type", "button")
              .disabled(model.connecting)
              .on("click", KeysMessage.ClickedConnectOpenRouter())
              .children(
                Icon(h, ExternalLink, "size-4"),
                model.connecting ? "Connecting…" : "Connect with OpenRouter",
              ),
          h.button
            .class(saveButton)
            .attr("type", "submit")
            .disabled(model.key.trim() === "")
            .children("Add key"),
        ),
      ),
  );
});

const KeysNoDepsInner = KeysDef.make({
  init: () => ({
    provider: "openrouter",
    label: "",
    key: "",
    connecting: false,
    removing: "",
    status: "",
    error: "",
  }),
  update: {
    PickedProvider: ($, { provider }) => $.evolve({ provider }),
    UpdatedLabel: ($, { text }) => $.evolve({ label: text }),
    UpdatedKey: ($, { text }) => $.evolve({ key: text }),
    SubmittedKey: ($) => {
      const key = $.model.key.trim();
      if (key === "") return $.model;
      const label = $.model.label.trim() === "" ? "taverne" : $.model.label.trim();
      return $.evolve({ key: "", label: "", status: "", error: "" }).run(
        ChangeKeys.make({ change: { _tag: "Add", provider: $.model.provider, key, label } }),
      );
    },
    ClickedConnectOpenRouter: ($) => {
      if ($.model.connecting) return $.model;
      const trimmed = $.model.label.trim();
      return $.evolve({ connecting: true, status: "", error: "" }).run(
        ConnectOpenRouter.make(trimmed === "" ? {} : { label: trimmed }),
      );
    },
    SucceededStartOAuth: ($, { url }) =>
      $.run(Router.Load.make({ href: url }).pipe(Command.asNoop)),
    ClickedUse: ($, { provider, id }) =>
      $.evolve({ status: "", error: "" }).run(
        ChangeKeys.make({ change: { _tag: "Use", provider, id } }),
      ),
    ClickedRemove: ($, { provider, id }) => $.evolve({ removing: `${provider}/${id}` }),
    ClickedConfirmRemove: ($, { provider, id }) =>
      $.evolve({ removing: "", status: "", error: "" }).run(
        ChangeKeys.make({ change: { _tag: "Remove", provider, id } }),
      ),
    ClickedKeepKey: ($) => $.evolve({ removing: "" }),
    SucceededChangeKeys: ($, { what }) => $.evolve({ connecting: false, status: what, error: "" }),
    FailedChangeKeys: ($, { reason }) => $.evolve({ connecting: false, status: "", error: reason }),
  },
  view,
});

/** Every provider key taverne keeps: pick the one in use, remove one, or add one. */
export const KeysNoDeps = KeysNoDepsInner;

export const Keys = KeysNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ListKeys.layer, ChangeKeys.layer, ConnectOpenRouter.layer).pipe(
      Layer.provide(Taverne.layer()),
    ),
  ),
);
