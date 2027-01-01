import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Worlds_Settings } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { input, Note, Panel, quietButton, saveButton } from "../../components/ui/Panel.ts";
import { Unsaved } from "../../components/unsaved/Unsaved.ts";
import { SettingsTag, WorldsTag } from "../../queries/tags.ts";
import { ReadWorldSettings } from "../../queries/worlds/ReadWorldSettings.ts";

const strategies: ReadonlyArray<{ readonly value: number; readonly label: string }> = [
  { value: 1, label: "Character lore first (Chat → Character → Global)" },
  { value: 2, label: "Global lore first (Global → Chat → Character)" },
  { value: 0, label: "Sorted evenly by insertion order" },
];

const WorldSettingsMessage = UiSchema.TaggedEnum({
  UpdatedNumber: { key: Schema.String, value: Schema.Number },
  UpdatedFlag: { key: Schema.String, value: Schema.Boolean },
  ClickedSave: {},
  ClickedDiscard: {},
  SucceededSave: {},
  FailedSave: { reason: Schema.String },
});
type WorldSettingsMessage = typeof WorldSettingsMessage.Type;

class SaveWorldSettings extends Command.Service<SaveWorldSettings>()("worlds/SaveWorldSettings", {
  args: { settings: Worlds_Settings },
  success: WorldSettingsMessage,
  invalidates: () => [SettingsTag, WorldsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ settings }) =>
        withReason(taverne.saveWorldSettings({ payload: settings })).pipe(
          Effect.match({
            onSuccess: () => WorldSettingsMessage.SucceededSave(),
            onFailure: (reason) => WorldSettingsMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

const WorldSettingsDef = Html.component({
  name: "WorldsSettings",
  model: Schema.Struct({
    draft: Schema.NullOr(Worlds_Settings),
    status: Schema.String,
    error: Schema.String,
  }),
  message: WorldSettingsMessage,
  queries: {
    settings: { query: ReadWorldSettings, args: () => ({}) },
  },
});

type H = Html.H<WorldSettingsMessage>;

const NumberField = (h: H, key: string, label: string, hint: string, value: number) =>
  h.label.class(cn("flex flex-col gap-1.5")).children(
    h.span.class(cn("text-sm font-medium")).children(label),
    h.span.class(cn("text-xs text-muted-foreground")).children(hint),
    h.input
      .class(cn(input, "mt-auto tabular-nums"))
      .attrs({ type: "number", inputmode: "numeric", min: "0" })
      .value(String(value))
      .on("input", ({ value }) => {
        const parsed = Math.max(0, Math.floor(Number(value)));
        return Number.isFinite(parsed)
          ? WorldSettingsMessage.UpdatedNumber({ key, value: parsed })
          : undefined;
      }),
  );

const Toggle = (h: H, key: string, label: string, hint: string, checked: boolean) =>
  h.label.class(cn("flex cursor-pointer items-start gap-2.5 text-sm")).children(
    h.input
      .class(cn("mt-0.5 size-4 shrink-0 accent-(--primary)"))
      .attr("type", "checkbox")
      .checked(checked)
      .on("change", ({ checked }) => WorldSettingsMessage.UpdatedFlag({ key, value: checked })),
    h.span
      .class(cn("flex flex-col gap-0.5"))
      .children(
        h.span.class(cn("font-medium")).children(label),
        h.span.class(cn("text-xs text-muted-foreground")).children(hint),
      ),
  );

const WorldsSettingsNoDeps = WorldSettingsDef.make({
  init: () => ({ draft: null, status: "", error: "" }),
  update: {
    UpdatedNumber: ($, { key, value }) => {
      const held = $.model.draft ?? AsyncResult.getOrElse($.queries.settings, () => undefined);
      return held === undefined
        ? $.model
        : $.evolve({ draft: { ...held, [key]: value }, status: "" });
    },
    UpdatedFlag: ($, { key, value }) => {
      const held = $.model.draft ?? AsyncResult.getOrElse($.queries.settings, () => undefined);
      return held === undefined
        ? $.model
        : $.evolve({ draft: { ...held, [key]: value }, status: "" });
    },
    ClickedSave: ($) =>
      $.model.draft === null
        ? $.model
        : $.evolve({ status: "", error: "" }).run(
            SaveWorldSettings.make({ settings: $.model.draft }),
          ),
    ClickedDiscard: ($) => $.evolve({ draft: null, status: "", error: "" }),
    SucceededSave: ($) => $.evolve({ draft: null, status: "Saved.", error: "" }),
    FailedSave: ($, { reason }) => $.evolve({ error: reason, status: "" }),
  },
  view: (h, model) => {
    const stored = AsyncResult.getOrElse(h.queries.settings, () => undefined);
    const active = model.draft ?? stored;
    if (AsyncResult.isFailure(h.queries.settings) && active === undefined)
      return h.p
        .class(cn("text-sm text-destructive"))
        .attr("role", "alert")
        .children("Could not read lorebook settings.");
    if (active === undefined)
      return h.p.class(cn("text-sm text-muted-foreground")).children("Loading…");
    return h.div.class(cn("flex flex-col gap-4")).children(
      Panel(
        h,
        "Scanning & token budget",
        "Controls how far back lorebook keys scan and how much of the context window activated entries may fill.",
      ).children(
        h.div
          .class(cn("grid gap-4 sm:grid-cols-2 lg:grid-cols-3"))
          .children(
            NumberField(
              h,
              "scan_depth",
              "Scan depth",
              "Recent messages checked for keywords (0 = constant only).",
              active.scan_depth,
            ),
            NumberField(
              h,
              "budget_percent",
              "Context budget %",
              "Percent of max context reserved for activated lore.",
              active.budget_percent,
            ),
            NumberField(
              h,
              "budget_cap",
              "Token cap",
              "Hard maximum tokens (0 = no cap beyond percent).",
              active.budget_cap,
            ),
          ),
        h.label.class(cn("flex flex-col gap-1.5")).children(
          h.span.class(cn("text-sm font-medium")).children("Insertion strategy"),
          h.span
            .class(cn("text-xs text-muted-foreground"))
            .children("Priority order when entries from different lorebook scopes compete."),
          h.select
            .class(cn(input, "px-2"))
            .value(String(active.character_strategy))
            .on("change", ({ value }) =>
              WorldSettingsMessage.UpdatedNumber({
                key: "character_strategy",
                value: Number(value),
              }),
            )
            .children(
              ...strategies.map((item) =>
                h.option.attr("value", String(item.value)).children(item.label),
              ),
            ),
        ),
      ),
      Panel(
        h,
        "Matching & recursion",
        "Global defaults inherited by entries that leave their own matching flags unset.",
      ).children(
        h.div
          .class(cn("grid gap-3 sm:grid-cols-2"))
          .children(
            Toggle(
              h,
              "recursive",
              "Recursive scanning",
              "Allow activated entries to trigger other entries.",
              active.recursive,
            ),
            Toggle(
              h,
              "include_names",
              "Include speaker names",
              "Prefix scanned messages with the speaker's name.",
              active.include_names,
            ),
            Toggle(
              h,
              "case_sensitive",
              "Case sensitive",
              "Match plain keywords with exact letter casing.",
              active.case_sensitive,
            ),
            Toggle(
              h,
              "match_whole_words",
              "Match whole words",
              "Require single-word keys to match on word boundaries.",
              active.match_whole_words,
            ),
            Toggle(
              h,
              "use_group_scoring",
              "Use group scoring",
              "Pick the inclusion-group entry matching the most keys.",
              active.use_group_scoring,
            ),
          ),
        h.div
          .class(cn("grid gap-4 sm:grid-cols-2 lg:grid-cols-3"))
          .children(
            NumberField(
              h,
              "max_recursion_steps",
              "Max recursion steps",
              "Maximum scan passes (0 = unlimited).",
              active.max_recursion_steps,
            ),
            NumberField(
              h,
              "min_activations",
              "Min activations",
              "Keep widening scan depth until at least this many entries trigger (0 = off).",
              active.min_activations,
            ),
            NumberField(
              h,
              "min_activations_depth_max",
              "Max min-activation depth",
              "Deepest scan depth allowed for min activations (0 = full chat).",
              active.min_activations_depth_max,
            ),
          ),
      ),
      h.div
        .class(
          cn(
            "flex flex-wrap items-center justify-end gap-2",
            model.draft !== null &&
              "sticky bottom-0 -mx-3 border-t border-border bg-background/90 px-3 py-3 backdrop-blur-md sm:static sm:mx-0 sm:border-0 sm:bg-transparent sm:p-0",
          ),
        )
        .children(
          Note(h, model.error, "error"),
          Note(h, model.status),
          model.draft !== null &&
            h.button
              .class(quietButton)
              .attr("type", "button")
              .on("click", WorldSettingsMessage.ClickedDiscard())
              .children("Discard"),
          h.button
            .class(saveButton)
            .attr("type", "button")
            .disabled(model.draft === null)
            .on("click", WorldSettingsMessage.ClickedSave())
            .children("Save settings"),
        ),
      Unsaved(h, { props: { dirty: model.draft !== null } }),
    );
  },
});

/** Global World Info settings section for SettingsPage. */
export const WorldsSettings = WorldsSettingsNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ReadWorldSettings.layer, SaveWorldSettings.layer).pipe(
      Layer.provide(Taverne.layer()),
    ),
  ),
);
