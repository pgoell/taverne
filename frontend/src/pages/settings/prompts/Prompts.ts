import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { ChevronDown, ChevronUp, Pencil } from "lucide";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { input, Note, Panel, quietButton, saveButton } from "../../../components/ui/Panel.ts";
import { ListPresets } from "../../../queries/settings/presets/ListPresets.ts";
import { type Preset, ReadPreset } from "../../../queries/settings/presets/ReadPreset.ts";
import { SettingsTag } from "../../../queries/tags.ts";
import { entriesOf, moved, type Placed, type Prompt, placesOf, toggled } from "./order.ts";

const Entry = Schema.Struct({ identifier: Schema.String, enabled: Schema.Boolean });

const Draft = Schema.Struct({
  identifier: Schema.String,
  name: Schema.String,
  role: Schema.String,
  content: Schema.String,
  injection_position: Schema.Number,
  injection_depth: Schema.String,
  injection_order: Schema.String,
  forbid_overrides: Schema.Boolean,
});
type Draft = typeof Draft.Type;

const DraftField = Schema.Literals([
  "name",
  "role",
  "content",
  "injection_position",
  "injection_depth",
  "injection_order",
]);

const PromptsMessage = UiSchema.TaggedEnum({
  ToggledPrompt: { identifier: Schema.String, enabled: Schema.Boolean },
  ClickedMove: { identifier: Schema.String, by: Schema.Literals([-1, 1]) },
  ClickedEdit: { identifier: Schema.String },
  UpdatedField: { field: DraftField, value: Schema.String },
  ClickedCancel: {},
  SubmittedPrompt: {},
  SucceededSaveOrder: {},
  FailedSaveOrder: { reason: Schema.String },
  SucceededChangePrompt: { name: Schema.String },
  FailedChangePrompt: { reason: Schema.String },
});
type PromptsMessage = typeof PromptsMessage.Type;

class SaveOrder extends Command.Service<SaveOrder>()("settings/SaveOrder", {
  args: { preset: Schema.String, order: Schema.Array(Entry) },
  success: PromptsMessage,
  mode: "queue",
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ preset, order }) =>
        withReason(taverne.setPromptOrder(preset, { payload: { order } })).pipe(
          Effect.match({
            onSuccess: () => PromptsMessage.SucceededSaveOrder(),
            onFailure: (reason) => PromptsMessage.FailedSaveOrder({ reason }),
          }),
        );
    }),
  );
}

const whole = (text: string) => {
  const parsed = Number.parseInt(text, 10);
  return Number.isNaN(parsed) ? 0 : parsed;
};

class ChangePrompt extends Command.Service<ChangePrompt>()("settings/ChangePrompt", {
  args: { preset: Schema.String, draft: Draft },
  success: PromptsMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ preset, draft: { identifier, injection_depth, injection_order, ...changed } }) =>
        withReason(
          taverne.changePresetPrompt(preset, identifier, {
            payload: {
              ...changed,
              injection_depth: whole(injection_depth),
              injection_order: whole(injection_order),
            },
          }),
        ).pipe(
          Effect.match({
            onSuccess: () => PromptsMessage.SucceededChangePrompt({ name: changed.name }),
            onFailure: (reason) => PromptsMessage.FailedChangePrompt({ reason }),
          }),
        );
    }),
  );
}

const PromptsModel = Schema.Struct({
  order: Schema.NullOr(Schema.Array(Entry)),
  saving: Schema.Number,
  editing: Schema.NullOr(Draft),
  status: Schema.String,
  error: Schema.String,
});
type PromptsModel = typeof PromptsModel.Type;

const orUndefined = <A, E>(result: AsyncResult.AsyncResult<A, E>): A | undefined =>
  AsyncResult.getOrElse(result, () => undefined);

const PromptsDef = Html.component({
  name: "Prompts",
  model: PromptsModel,
  message: PromptsMessage,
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

type H = Html.H<PromptsMessage>;

const placesNow = (
  preset: Preset | undefined,
  pending: PromptsModel["order"],
): ReadonlyArray<Placed> => {
  const fetched = preset === undefined ? [] : placesOf(preset);
  if (pending === null) return fetched;
  const prompts = new Map(fetched.map((place) => [place.identifier, place.prompt]));
  return pending.map(({ identifier, enabled }) => ({
    identifier,
    enabled,
    prompt: prompts.get(identifier),
  }));
};

const roles = ["system", "user", "assistant"] as const;

const where = (prompt: Prompt) =>
  prompt.injection_position === 1
    ? `In chat, depth ${prompt.injection_depth}`
    : prompt.marker
      ? "Filled in by taverne"
      : "";

const iconButton = cn(
  "flex size-9 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:pointer-events-none disabled:opacity-30 sm:size-8",
);

const Switch = (h: H, prompt: Prompt, enabled: boolean) =>
  h.button
    .class(
      cn(
        "relative h-6 w-10 shrink-0 rounded-full border border-border bg-input transition-colors",
        enabled && "border-primary/60 bg-primary/70",
      ),
    )
    .attrs({
      type: "button",
      role: "switch",
      "aria-checked": enabled ? "true" : "false",
      "aria-label": `Send ${prompt.name}`,
    })
    .on("click", PromptsMessage.ToggledPrompt({ identifier: prompt.identifier, enabled: !enabled }))
    .children(
      h.span.class(
        cn(
          "absolute top-0.5 left-0.5 size-4.5 rounded-full bg-foreground/80 transition-transform",
          enabled && "translate-x-4 bg-primary-foreground",
        ),
      ),
    );

const Row = (h: H, place: Placed, prompt: Prompt, first: boolean, last: boolean) =>
  h.div
    .class(
      cn(
        "flex items-center gap-1.5 rounded-lg px-2 py-2 transition-colors hover:bg-accent/50 sm:gap-3",
        !place.enabled && "opacity-60",
      ),
    )
    .children(
      Switch(h, prompt, place.enabled),
      h.div
        .class(cn("ml-1.5 flex min-w-0 flex-1 flex-col sm:ml-0"))
        .children(
          h.span.class(cn("truncate text-sm font-medium")).children(prompt.name),
          h.span
            .class(cn("truncate text-xs text-muted-foreground"))
            .children([prompt.role, where(prompt)].filter((part) => part !== "").join(" · ")),
        ),
      h.button
        .class(iconButton)
        .attrs({ type: "button", "aria-label": `Move ${prompt.name} up`, title: "Move up" })
        .disabled(first)
        .on("click", PromptsMessage.ClickedMove({ identifier: prompt.identifier, by: -1 }))
        .children(Icon(h, ChevronUp, "size-4")),
      h.button
        .class(iconButton)
        .attrs({ type: "button", "aria-label": `Move ${prompt.name} down`, title: "Move down" })
        .disabled(last)
        .on("click", PromptsMessage.ClickedMove({ identifier: prompt.identifier, by: 1 }))
        .children(Icon(h, ChevronDown, "size-4")),
      h.button
        .class(iconButton)
        .attrs({ type: "button", "aria-label": `Edit ${prompt.name}`, title: "Edit" })
        .disabled(prompt.marker)
        .on("click", PromptsMessage.ClickedEdit({ identifier: prompt.identifier }))
        .children(Icon(h, Pencil, "size-4")),
    );

const field = cn("flex flex-col gap-1.5 text-sm font-medium");
const select = cn(input, "px-2");

const Editor = (h: H, draft: Draft) =>
  h.form
    .class(
      cn("my-1 flex flex-col gap-3 rounded-lg border border-primary/30 bg-black/20 p-3 sm:p-4"),
    )
    .on("submit", PromptsMessage.SubmittedPrompt())
    .children(
      h.div.class(cn("grid gap-3 sm:grid-cols-[1fr_10rem]")).children(
        h.label.class(field).children(
          "Name",
          h.input
            .class(input)
            .value(draft.name)
            .on("input", ({ value }) => PromptsMessage.UpdatedField({ field: "name", value })),
        ),
        h.label.class(field).children(
          "Role",
          h.select
            .class(select)
            .value(draft.role)
            .on("change", ({ value }) => PromptsMessage.UpdatedField({ field: "role", value }))
            .children(...roles.map((role) => h.option.attr("value", role).children(role))),
        ),
      ),
      h.label.class(field).children(
        "Content",
        h.textarea
          .class(cn(input, "h-auto min-h-40 py-2 font-mono text-[13px] leading-6"))
          .attrs({ rows: "8", placeholder: "Macros such as {{char}} and {{user}} work here." })
          .value(draft.content)
          .on("input", ({ value }) => PromptsMessage.UpdatedField({ field: "content", value })),
      ),
      h.div.class(cn("grid grid-cols-2 gap-3 sm:grid-cols-[1fr_7rem_7rem]")).children(
        h.label.class(cn(field, "col-span-2 sm:col-span-1")).children(
          "Place",
          h.select
            .class(select)
            .value(String(draft.injection_position))
            .on("change", ({ value }) =>
              PromptsMessage.UpdatedField({ field: "injection_position", value }),
            )
            .children(
              h.option.attr("value", "0").children("Where the order puts it"),
              h.option.attr("value", "1").children("Inside the chat, at a depth"),
            ),
        ),
        draft.injection_position === 1 &&
          h.label.class(field).children(
            "Depth",
            h.input
              .class(input)
              .attrs({ type: "number", min: "0", inputmode: "numeric" })
              .value(draft.injection_depth)
              .on("input", ({ value }) =>
                PromptsMessage.UpdatedField({ field: "injection_depth", value }),
              ),
          ),
        draft.injection_position === 1 &&
          h.label.class(field).children(
            "Order",
            h.input
              .class(input)
              .attrs({ type: "number", inputmode: "numeric" })
              .value(draft.injection_order)
              .on("input", ({ value }) =>
                PromptsMessage.UpdatedField({ field: "injection_order", value }),
              ),
          ),
      ),
      h.div.class(cn("flex items-center justify-end gap-2")).children(
        h.button
          .class(quietButton)
          .attr("type", "button")
          .on("click", PromptsMessage.ClickedCancel())
          .children("Cancel"),
        h.button
          .class(saveButton)
          .attr("type", "submit")
          .disabled(draft.name.trim() === "")
          .children("Save prompt"),
      ),
    );

const view = PromptsDef.fragment((h, model: PromptsModel) => {
  const name = orUndefined(h.queries.presets)?.active ?? "";
  const places = placesNow(orUndefined(h.queries.preset), model.order);
  const shown = places.flatMap((place) =>
    place.prompt === undefined ? [] : [{ place, prompt: place.prompt }],
  );
  const on = shown.filter(({ place }) => place.enabled).length;
  return h.div
    .class(cn("flex flex-col gap-4"))
    .children(
      Panel(
        h,
        "Prompt order",
        name === ""
          ? "The prompts of the preset in use."
          : `The prompts of ${name}, top to bottom as they are sent. ${on} of ${shown.length} are on.`,
      ).children(
        Note(h, model.error, "error"),
        Note(h, model.status),
        AsyncResult.isFailure(h.queries.preset)
          ? Note(h, "The preset did not load.", "error")
          : shown.length === 0
            ? Note(
                h,
                AsyncResult.isSuccess(h.queries.preset)
                  ? "This preset has no prompts."
                  : "Loading…",
              )
            : h.div
                .class(cn("-mx-2 flex flex-col"))
                .children(
                  ...shown.flatMap(({ place, prompt }, index) => [
                    Row(h, place, prompt, index === 0, index === shown.length - 1),
                    model.editing?.identifier === prompt.identifier && Editor(h, model.editing),
                  ]),
                ),
      ),
    );
});

const draftOf = (prompt: Prompt): Draft => ({
  identifier: prompt.identifier,
  name: prompt.name,
  role: prompt.role,
  content: prompt.content,
  injection_position: prompt.injection_position,
  injection_depth: String(prompt.injection_depth),
  injection_order: String(prompt.injection_order),
  forbid_overrides: prompt.forbid_overrides,
});

const withField = (draft: Draft, field: typeof DraftField.Type, value: string): Draft => {
  if (field === "injection_position") return { ...draft, injection_position: whole(value) };
  return { ...draft, [field]: value };
};

const PromptsNoDepsInner = PromptsDef.make({
  init: () => ({ order: null, saving: 0, editing: null, status: "", error: "" }),
  update: {
    ToggledPrompt: ($, { identifier, enabled }) => {
      const preset = orUndefined($.queries.presets)?.active;
      if (preset === undefined || preset === null) return $.model;
      const order = entriesOf(
        toggled(placesNow(orUndefined($.queries.preset), $.model.order), identifier, enabled),
      );
      return $.evolve({ order, saving: (n) => n + 1, status: "", error: "" }).run(
        SaveOrder.make({ preset, order }),
      );
    },
    ClickedMove: ($, { identifier, by }) => {
      const preset = orUndefined($.queries.presets)?.active;
      if (preset === undefined || preset === null) return $.model;
      const order = entriesOf(
        moved(placesNow(orUndefined($.queries.preset), $.model.order), identifier, by),
      );
      return $.evolve({ order, saving: (n) => n + 1, status: "", error: "" }).run(
        SaveOrder.make({ preset, order }),
      );
    },
    ClickedEdit: ($, { identifier }) => {
      const place = placesNow(orUndefined($.queries.preset), $.model.order).find(
        (place) => place.identifier === identifier,
      );
      return place?.prompt === undefined
        ? $.model
        : $.evolve({ editing: draftOf(place.prompt), status: "", error: "" });
    },
    UpdatedField: ($, { field, value }) =>
      $.evolve({ editing: (draft) => (draft === null ? null : withField(draft, field, value)) }),
    ClickedCancel: ($) => $.evolve({ editing: null }),
    SubmittedPrompt: ($) => {
      const preset = orUndefined($.queries.presets)?.active;
      const draft = $.model.editing;
      if (preset === undefined || preset === null || draft === null) return $.model;
      return $.evolve({ status: "", error: "" }).run(ChangePrompt.make({ preset, draft }));
    },
    SucceededSaveOrder: ($) =>
      $.evolve({
        saving: (n) => n - 1,
        order: (order) => ($.model.saving <= 1 ? null : order),
      }),
    FailedSaveOrder: ($, { reason }) =>
      $.evolve({ saving: (n) => n - 1, order: null, error: reason }),
    SucceededChangePrompt: ($, { name }) =>
      $.evolve({ editing: null, status: `${name} is saved.`, error: "" }),
    FailedChangePrompt: ($, { reason }) => $.evolve({ error: reason }),
  },
  view,
});

/** The settings tab that orders, turns on and off, and edits the prompts of the preset in use. */
export const PromptsNoDeps = PromptsNoDepsInner;

export const Prompts = PromptsNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ListPresets.layer, ReadPreset.layer, SaveOrder.layer, ChangePrompt.layer).pipe(
      Layer.provide(Taverne.layer()),
    ),
  ),
);
