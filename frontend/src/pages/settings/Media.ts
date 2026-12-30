import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { AlertTriangle, WandSparkles } from "lucide";
import {
  type Display_ManagedScript,
  type Display_Overview,
  Display_SourceKind,
} from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { Note, Panel, Switch } from "../../components/ui/Panel.ts";
import { MediaChoice, ReadExternalMedia } from "../../queries/settings/media/ReadExternalMedia.ts";
import { MessageLook, ReadMessageLook } from "../../queries/settings/media/ReadMessageLook.ts";
import { ReadRegexOverview } from "../../queries/settings/media/ReadRegexOverview.ts";
import { SettingsTag } from "../../queries/tags.ts";
import { assistantUrl } from "../../routes.ts";
import { Prose, render } from "../chat/messages/prose/Prose.ts";
import { regexProblem } from "../chat/messages/prose/scripts/display.ts";
import { RegexEditor } from "./RegexEditor.ts";

const MediaMessage = UiSchema.TaggedEnum({
  ToggledExternalMedia: { forbid: Schema.Boolean },
  SettledCard: { card: Schema.String, choice: MediaChoice },
  ChoseLook: { look: MessageLook },
  ToggledThinking: { show: Schema.Boolean },
  ToggledInternalStates: { show: Schema.Boolean },
  ToggledScript: { id: Schema.String, disabled: Schema.Boolean },
  ToggledAllowed: {
    kind: Display_SourceKind,
    api: Schema.NullOr(Schema.String),
    name: Schema.String,
    allowed: Schema.Boolean,
  },
  SucceededSave: {},
  FailedSave: { reason: Schema.String },
});
type MediaMessage = typeof MediaMessage.Type;

class SwitchExternalMedia extends Command.Service<SwitchExternalMedia>()(
  "settings/SwitchExternalMedia",
  {
    args: { forbid: Schema.Boolean },
    success: MediaMessage,
    invalidates: () => [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ forbid }) =>
        withReason(taverne.switchExternalMedia({ payload: { forbid } })).pipe(
          Effect.match({
            onSuccess: () => MediaMessage.SucceededSave(),
            onFailure: (reason) => MediaMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

class SettleExternalMedia extends Command.Service<SettleExternalMedia>()(
  "settings/SettleExternalMedia",
  {
    args: { card: Schema.String, choice: MediaChoice },
    success: MediaMessage,
    invalidates: () => [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, choice }) =>
        withReason(taverne.settleExternalMedia(card, { payload: { choice } })).pipe(
          Effect.match({
            onSuccess: () => MediaMessage.SucceededSave(),
            onFailure: (reason) => MediaMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

class ChangeMessageLook extends Command.Service<ChangeMessageLook>()("settings/ChangeMessageLook", {
  args: {
    look: Schema.optional(MessageLook),
    showThinking: Schema.optional(Schema.Boolean),
    showInternalStates: Schema.optional(Schema.Boolean),
  },
  success: MediaMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ look, showThinking, showInternalStates }) =>
        withReason(
          taverne.changeMessageLook({
            payload: {
              ...(look === undefined ? {} : { look }),
              ...(showThinking === undefined ? {} : { show_thinking: showThinking }),
              ...(showInternalStates === undefined
                ? {}
                : { show_internal_states: showInternalStates }),
            },
          }),
        ).pipe(
          Effect.match({
            onSuccess: () => MediaMessage.SucceededSave(),
            onFailure: (reason) => MediaMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

class ToggleGlobalScript extends Command.Service<ToggleGlobalScript>()(
  "settings/ToggleGlobalScript",
  {
    args: { id: Schema.String, disabled: Schema.Boolean },
    success: MediaMessage,
    invalidates: () => [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ id, disabled }) =>
        withReason(taverne.toggleRegexScript(id, { payload: { disabled } })).pipe(
          Effect.match({
            onSuccess: () => MediaMessage.SucceededSave(),
            onFailure: (reason) => MediaMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

class SetBundledAllowed extends Command.Service<SetBundledAllowed>()("settings/SetBundledAllowed", {
  args: {
    kind: Display_SourceKind,
    api: Schema.NullOr(Schema.String),
    name: Schema.String,
    allowed: Schema.Boolean,
  },
  success: MediaMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ kind, api, name, allowed }) =>
        withReason(
          taverne.setRegexAllowed({
            payload: { kind, name, allowed, ...(api === null ? {} : { api }) },
          }),
        ).pipe(
          Effect.match({
            onSuccess: () => MediaMessage.SucceededSave(),
            onFailure: (reason) => MediaMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

const MediaModel = Schema.Struct({ error: Schema.String });

const MediaDef = Html.component({
  name: "Media",
  model: MediaModel,
  message: MediaMessage,
  queries: {
    external: { query: ReadExternalMedia, args: () => ({}) },
    look: { query: ReadMessageLook, args: () => ({}) },
    regex: { query: ReadRegexOverview, args: () => ({}) },
  },
});

type H = Html.H<MediaMessage>;

/** Sample template snippet rendered live so the user sees Theme vs As written at a glance. */
const previewSample = `<div style="max-width: 340px; background: #111; border-radius: 16px; padding: 10px; border: 1px solid #333;">
  <div style="background: #1c1c1e; border-radius: 10px; padding: 8px; display: flex; flex-direction: column; gap: 6px;">
    <div style="align-self: flex-start; background: #3a3a3c; color: #fff; border-radius: 12px; padding: 4px 10px; font-size: 12px;">Incoming message</div>
    <div style="align-self: flex-end; background: #0a84ff; color: #fff; border-radius: 12px; padding: 4px 10px; font-size: 12px;">Sent reply</div>
    <div style="display: flex; gap: 6px; margin-top: 2px;">
      <span style="background: #34c759; color: #fff; border-radius: 999px; padding: 2px 8px; font-size: 11px;">Accept</span>
      <span style="background: #ff3b30; color: #fff; border-radius: 999px; padding: 2px 8px; font-size: 11px;">Decline</span>
    </div>
  </div>
</div>`;

const CardRow = (h: H, card: string, choice: "allowed" | "forbidden") =>
  h.div
    .class(cn("flex items-center gap-3 rounded-lg px-2 py-1.5 text-sm hover:bg-accent/50"))
    .children(
      h.span.class(cn("min-w-0 flex-1 truncate")).children(card),
      h.span
        .class(
          cn(
            "rounded-full px-2 py-0.5 text-[11px]",
            choice === "allowed"
              ? "bg-primary/20 text-foreground"
              : "bg-muted text-muted-foreground",
          ),
        )
        .children(choice === "allowed" ? "always loads" : "never loads"),
      h.button
        .class(
          cn(
            "shrink-0 rounded-md px-2 py-1 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
          ),
        )
        .attrs({ type: "button", "aria-label": `Follow the switch for ${card}` })
        .on("click", MediaMessage.SettledCard({ card, choice: "global" }))
        .children("Follow the switch"),
    );

const scopeLabel = (script: Display_ManagedScript) =>
  script.markdown_only ? "display" : script.prompt_only ? "prompt" : "stored";

const ScriptRow = (h: H, script: Display_ManagedScript) => {
  const issue = !script.disabled ? regexProblem(script.find) : undefined;
  return h.div
    .class(
      cn(
        "flex items-start gap-3 rounded-lg px-2 py-2 text-sm hover:bg-accent/50",
        script.disabled && "opacity-60",
      ),
    )
    .children(
      Switch(
        h,
        !script.disabled,
        `Enable ${script.name || script.id}`,
        MediaMessage.ToggledScript({ id: script.id, disabled: !script.disabled }),
      ),
      h.div.class(cn("flex min-w-0 flex-1 flex-col gap-0.5")).children(
        h.div.class(cn("flex flex-wrap items-center gap-2")).children(
          h.span.class(cn("truncate font-medium")).children(script.name || script.id),
          h.span
            .class(cn("rounded-full bg-muted px-2 py-0.5 text-[11px] text-muted-foreground"))
            .children(scopeLabel(script)),
          issue !== undefined &&
            h.span
              .class(
                cn(
                  "inline-flex items-center gap-1 rounded-full bg-destructive/15 px-2 py-0.5 text-[11px] text-destructive",
                ),
              )
              .attr("title", issue)
              .children(Icon(h, AlertTriangle, "size-3"), "Invalid regex"),
        ),
        h.code
          .class(cn("truncate font-mono text-xs text-muted-foreground"))
          .children(script.find || "(empty pattern)"),
      ),
    );
};

const RegexPanel = (h: H, overview: Display_Overview | undefined) => {
  const preset = overview?.active_preset;
  const global = overview?.global ?? [];
  const allowedCards = overview?.allowed_cards ?? [];
  return Panel(
    h,
    "Display regex scripts",
    "Regex scripts transform reply markup before it renders. Bundled preset and character scripts run only when allowed.",
  ).children(
    preset !== undefined &&
      preset !== null &&
      h.div
        .class(cn("flex items-center gap-4 rounded-lg border border-border bg-black/15 p-3"))
        .children(
          Switch(
            h,
            preset.allowed,
            `Allow scripts from preset ${preset.name}`,
            MediaMessage.ToggledAllowed({
              kind: "preset",
              api: preset.api ?? null,
              name: preset.name,
              allowed: !preset.allowed,
            }),
          ),
          h.div
            .class(cn("min-w-0 flex-1"))
            .children(
              h.div.class(cn("text-sm font-medium")).children(`Preset "${preset.name}"`),
              h.p
                .class(cn("text-xs text-muted-foreground"))
                .children(
                  preset.display_count > 0
                    ? `${preset.display_count} display ${preset.display_count === 1 ? "script" : "scripts"} bundled.`
                    : "This preset bundles no enabled display scripts.",
                ),
            ),
        ),
    global.length > 0
      ? h.div
          .class(cn("-mx-2 flex flex-col"))
          .children(...global.map((script) => ScriptRow(h, script)))
      : Note(h, "No global regex scripts are configured in settings.json."),
    RegexEditor(h, { key: "regex-editor", props: { scripts: global } }),
    h.div.class(cn("flex justify-end")).children(
      h.a
        .class(
          cn(
            "inline-flex h-8 items-center gap-1.5 rounded-md border border-border px-2.5 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
          ),
        )
        .attr("href", assistantUrl())
        .children(
          Icon(h, WandSparkles, "size-3.5 text-primary"),
          "Ask Assistant to write a script",
        ),
    ),
    allowedCards.length > 0 &&
      h.div.class(cn("flex flex-col gap-1 border-t border-border pt-3")).children(
        h.span
          .class(cn("text-xs font-medium tracking-wide text-muted-foreground uppercase"))
          .children("Characters allowed to run bundled scripts"),
        ...allowedCards.map((card) =>
          h.div
            .class(cn("flex items-center gap-3 rounded-lg px-2 py-1 text-sm hover:bg-accent/50"))
            .children(
              h.span.class(cn("min-w-0 flex-1 truncate")).children(card),
              h.button
                .class(
                  cn(
                    "shrink-0 rounded-md px-2 py-1 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
                  ),
                )
                .attr("type", "button")
                .on(
                  "click",
                  MediaMessage.ToggledAllowed({
                    kind: "card",
                    api: null,
                    name: card,
                    allowed: false,
                  }),
                )
                .children("Disallow"),
            ),
        ),
      ),
  );
};

const view = MediaDef.fragment((h, model: typeof MediaModel.Type) => {
  const external = AsyncResult.getOrElse(h.queries.external, () => undefined);
  const overview = AsyncResult.getOrElse(h.queries.regex, () => undefined);
  const forbid = external?.forbid ?? true;
  const settled = [
    ...(external?.allowed ?? []).map((card) => ({ card, choice: "allowed" as const })),
    ...(external?.forbidden ?? []).map((card) => ({ card, choice: "forbidden" as const })),
  ];
  const lookSettings = AsyncResult.getOrElse(h.queries.look, () => ({
    look: "theme" as const,
    show_thinking: true,
    show_internal_states: true,
  }));
  const written = lookSettings.look === "written";
  const showThinking = lookSettings.show_thinking;
  const showInternalStates = lookSettings.show_internal_states;
  return h.div
    .class(cn("flex flex-col gap-4"))
    .children(
      Note(h, model.error, "error"),
      Panel(
        h,
        "Reply display",
        "Control which auxiliary sections appear alongside roleplay prose.",
      ).children(
        h.div
          .class(cn("flex items-center gap-4"))
          .children(
            Switch(
              h,
              showThinking,
              "Show thinking blocks",
              MediaMessage.ToggledThinking({ show: !showThinking }),
            ),
            h.div.children(
              h.div.class(cn("text-sm font-medium")).children("Show thinking blocks"),
              h.p
                .class(cn("text-sm text-muted-foreground"))
                .children(
                  showThinking
                    ? "Reasoning appears as a quiet collapsible line above replies."
                    : "Reasoning stays hidden on replies; only a brief live status shows while waiting for story text.",
                ),
            ),
          ),
        h.div
          .class(cn("flex items-center gap-4 border-t border-border pt-3"))
          .children(
            Switch(
              h,
              showInternalStates,
              "Show internal states",
              MediaMessage.ToggledInternalStates({ show: !showInternalStates }),
            ),
            h.div.children(
              h.div.class(cn("text-sm font-medium")).children("Show internal states"),
              h.p
                .class(cn("text-sm text-muted-foreground"))
                .children(
                  showInternalStates
                    ? "Tracker blocks appear closed by default below replies and stream immediately."
                    : "Internal states and folded tracker sections are hidden from replies.",
                ),
            ),
          ),
      ),
      Panel(
        h,
        "Template rendering",
        "HTML phones, status HUDs, call screens and tracker cards drawn inside replies.",
      ).children(
        h.div
          .class(cn("flex items-center gap-4"))
          .children(
            Switch(
              h,
              written,
              "Show templates as written",
              MediaMessage.ChoseLook({ look: written ? "theme" : "written" }),
            ),
            h.div.children(
              h.div.class(cn("text-sm font-medium")).children("Show templates as written"),
              h.p
                .class(cn("text-sm text-muted-foreground"))
                .children(
                  written
                    ? "Each reply keeps the colours and fonts it chose, as in SillyTavern."
                    : "Their colours and fonts follow Taverne's palette while keeping layout and semantic accents.",
                ),
            ),
          ),
        h.div
          .class(cn("rounded-lg border border-border bg-black/15 p-3"))
          .children(Prose(h, render(previewSample, "allowed", "settings-preview"))),
      ),
      RegexPanel(h, overview),
      Panel(
        h,
        "External media",
        "Messages can name pictures, sound and video on other sites. Loading one tells that site you are reading the message.",
      ).children(
        h.div
          .class(cn("flex items-center gap-4"))
          .children(
            Switch(
              h,
              forbid,
              "Block external media",
              MediaMessage.ToggledExternalMedia({ forbid: !forbid }),
            ),
            h.div.children(
              h.div.class(cn("text-sm font-medium")).children("Block external media"),
              h.p
                .class(cn("text-sm text-muted-foreground"))
                .children(
                  forbid
                    ? "Only pictures, sound and video from taverne itself load. A chat shows a note where the rest was."
                    : "Every message loads whatever it names, from any site.",
                ),
            ),
          ),
      ),
      settled.length > 0 &&
        Panel(
          h,
          "Characters that settle it themselves",
          "These chats keep their own answer, whichever way the switch is thrown.",
        ).children(
          h.div
            .class(cn("-mx-2 flex flex-col gap-0.5"))
            .children(...settled.map(({ card, choice }) => CardRow(h, card, choice))),
        ),
    );
});

const MediaNoDepsInner = MediaDef.make({
  init: () => ({ error: "" }),
  update: {
    ToggledExternalMedia: ($, { forbid }) =>
      $.evolve({ error: "" }).run(SwitchExternalMedia.make({ forbid })),
    SettledCard: ($, { card, choice }) =>
      $.evolve({ error: "" }).run(SettleExternalMedia.make({ card, choice })),
    ChoseLook: ($, { look }) => $.evolve({ error: "" }).run(ChangeMessageLook.make({ look })),
    ToggledThinking: ($, { show }) =>
      $.evolve({ error: "" }).run(ChangeMessageLook.make({ showThinking: show })),
    ToggledInternalStates: ($, { show }) =>
      $.evolve({ error: "" }).run(ChangeMessageLook.make({ showInternalStates: show })),
    ToggledScript: ($, { id, disabled }) =>
      $.evolve({ error: "" }).run(ToggleGlobalScript.make({ id, disabled })),
    ToggledAllowed: ($, { kind, api, name, allowed }) =>
      $.evolve({ error: "" }).run(SetBundledAllowed.make({ kind, api, name, allowed })),
    SucceededSave: ($) => $.evolve({ error: "" }),
    FailedSave: ($, { reason }) => $.evolve({ error: reason }),
  },
  view,
});

/** The settings tab for template rendering, display regex scripts, and external media. */
export const MediaNoDeps = MediaNoDepsInner;

export const Media = MediaNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ReadExternalMedia.layer,
      ReadMessageLook.layer,
      ReadRegexOverview.layer,
      ChangeMessageLook.layer,
      SwitchExternalMedia.layer,
      SettleExternalMedia.layer,
      ToggleGlobalScript.layer,
      SetBundledAllowed.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
