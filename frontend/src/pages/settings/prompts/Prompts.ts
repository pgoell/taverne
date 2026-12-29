import { Component } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { ChevronDown, ChevronUp, GripVertical, Pencil, Plus, Trash2, WandSparkles } from "lucide";
import { Taverne } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { input, Note, Panel, quietButton } from "../../../components/ui/Panel.ts";
import { Unsaved } from "../../../components/unsaved/Unsaved.ts";
import { ListPresets } from "../../../queries/settings/presets/ListPresets.ts";
import { type Preset, ReadPreset } from "../../../queries/settings/presets/ReadPreset.ts";
import { assistantUrl } from "../../../routes.ts";
import {
  ChangePrompt,
  DeletePrompt,
  Entry,
  FilterKind,
  PickPreset,
  PromptsMessage,
  SaveOrder,
  whole,
} from "./actions.ts";
import { entriesOf, moved, type Placed, type Prompt, placesOf, toggled } from "./order.ts";
import { approxTokens, Draft, type DraftField, PromptEditor } from "./PromptEditor.ts";

const PromptsModel = Schema.Struct({
  order: Schema.NullOr(Schema.Array(Entry)),
  saving: Schema.Number,
  editing: Schema.NullOr(Draft),
  dragging: Schema.NullOr(Schema.String),
  confirmDelete: Schema.NullOr(Schema.String),
  filter: FilterKind,
  search: Schema.String,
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

const reordered = (
  places: ReadonlyArray<Placed>,
  sourceId: string,
  targetId: string,
): ReadonlyArray<Placed> => {
  if (sourceId === targetId) return places;
  const from = places.findIndex((place) => place.identifier === sourceId);
  const to = places.findIndex((place) => place.identifier === targetId);
  if (from < 0 || to < 0) return places;
  const next = [...places];
  const [movedItem] = next.splice(from, 1);
  if (movedItem === undefined) return places;
  next.splice(to, 0, movedItem);
  return next;
};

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

const Row = (
  h: H,
  options: {
    readonly place: Placed;
    readonly prompt: Prompt;
    readonly first: boolean;
    readonly last: boolean;
    readonly draggable: boolean;
    readonly dragging: boolean;
    readonly confirmingDelete: boolean;
  },
) => {
  const { place, prompt } = options;
  const tokens = prompt.marker ? 0 : approxTokens(prompt.content);
  return h.div
    .class(
      cn(
        "flex items-center gap-1 rounded-lg px-2 py-2 transition-colors hover:bg-accent/50 sm:gap-2",
        !place.enabled && "opacity-60",
        options.dragging && "bg-primary/10 ring-1 ring-primary/40",
      ),
    )
    .attrs({ draggable: options.draggable ? "true" : undefined })
    .on("dragstart", PromptsMessage.StartedDrag({ identifier: prompt.identifier }))
    .on("dragover", PromptsMessage.StartedDrag({ identifier: prompt.identifier }), {
      preventDefault: true,
    })
    .on("drop", PromptsMessage.DroppedOn({ target: prompt.identifier }), { preventDefault: true })
    .on("dragend", PromptsMessage.EndedDrag())
    .children(
      options.draggable &&
        h.span
          .class(cn("hidden cursor-grab text-muted-foreground/60 sm:inline-flex"))
          .attr("aria-hidden", "true")
          .children(Icon(h, GripVertical, "size-4")),
      Switch(h, prompt, place.enabled),
      h.div
        .class(cn("ml-1 flex min-w-0 flex-1 flex-col sm:ml-0"))
        .children(
          h.div
            .class(cn("flex items-center gap-2"))
            .children(
              h.span.class(cn("truncate text-sm font-medium")).children(prompt.name),
              tokens > 0 &&
                h.span
                  .class(
                    cn(
                      "shrink-0 rounded-full bg-muted px-1.5 py-0.5 text-[11px] text-muted-foreground tabular-nums",
                    ),
                  )
                  .children(`~${tokens}t`),
            ),
          h.span
            .class(cn("truncate text-xs text-muted-foreground"))
            .children([prompt.role, where(prompt)].filter((part) => part !== "").join(" · ")),
        ),
      h.button
        .class(iconButton)
        .attrs({ type: "button", "aria-label": `Move ${prompt.name} up`, title: "Move up" })
        .disabled(options.first)
        .on("click", PromptsMessage.ClickedMove({ identifier: prompt.identifier, by: -1 }))
        .children(Icon(h, ChevronUp, "size-4")),
      h.button
        .class(iconButton)
        .attrs({ type: "button", "aria-label": `Move ${prompt.name} down`, title: "Move down" })
        .disabled(options.last)
        .on("click", PromptsMessage.ClickedMove({ identifier: prompt.identifier, by: 1 }))
        .children(Icon(h, ChevronDown, "size-4")),
      h.button
        .class(iconButton)
        .attrs({ type: "button", "aria-label": `Edit ${prompt.name}`, title: "Edit" })
        .disabled(prompt.marker)
        .on("click", PromptsMessage.ClickedEdit({ identifier: prompt.identifier }))
        .children(Icon(h, Pencil, "size-4")),
      !prompt.marker &&
        !prompt.system_prompt &&
        h.button
          .class(
            cn(
              iconButton,
              "hover:text-destructive",
              options.confirmingDelete && "w-auto bg-destructive/15 px-2 text-xs text-destructive",
            ),
          )
          .attrs({
            type: "button",
            "aria-label": options.confirmingDelete
              ? `Confirm delete ${prompt.name}`
              : `Delete ${prompt.name}`,
            title: options.confirmingDelete ? "Click again to delete" : "Delete",
          })
          .on("click", PromptsMessage.ClickedDelete({ identifier: prompt.identifier }))
          .children(Icon(h, Trash2, "size-4"), options.confirmingDelete && "Delete?"),
    );
};

const filterButton = (h: H, active: boolean, label: string, filter: FilterKind) =>
  h.button
    .class(
      cn(
        "h-8 rounded-md px-2.5 text-xs transition-colors hover:bg-accent",
        active ? "bg-accent font-medium text-foreground" : "text-muted-foreground",
      ),
    )
    .attrs({ type: "button", "aria-pressed": active ? "true" : "false" })
    .on("click", PromptsMessage.UpdatedFilter({ filter }))
    .children(label);

const editorFor = (h: H, draft: Draft) =>
  PromptEditor(h, {
    draft,
    onField: (field, value) => PromptsMessage.UpdatedField({ field, value }),
    onForbid: (forbid) => PromptsMessage.ToggledForbid({ forbid }),
    onCancel: PromptsMessage.ClickedCancel(),
    onSubmit: PromptsMessage.SubmittedPrompt(),
  });

const view = PromptsDef.fragment((h, model: PromptsModel) => {
  const presets = orUndefined(h.queries.presets);
  const name = presets?.active ?? "";
  const places = placesNow(orUndefined(h.queries.preset), model.order);
  const all = places.flatMap((place) =>
    place.prompt === undefined ? [] : [{ place, prompt: place.prompt }],
  );
  const needle = model.search.trim().toLowerCase();
  const filtered = all.filter(({ place, prompt }) => {
    if (model.filter === "enabled" && !place.enabled) return false;
    if (model.filter === "disabled" && place.enabled) return false;
    if (needle === "") return true;
    return (
      prompt.name.toLowerCase().includes(needle) ||
      prompt.role.toLowerCase().includes(needle) ||
      prompt.content.toLowerCase().includes(needle)
    );
  });
  const on = all.filter(({ place }) => place.enabled).length;
  const canDrag = model.filter === "all" && needle === "";
  return h.div.class(cn("flex flex-col gap-4")).children(
    Panel(
      h,
      "Prompt order",
      name === ""
        ? "The prompts of the preset in use."
        : `${on} of ${all.length} prompts are enabled in ${name}. Drag rows or use arrows to reorder.`,
    ).children(
      h.div.class(cn("flex flex-wrap items-center gap-2")).children(
        h.select
          .class(cn(input, "w-auto min-w-44 flex-1 px-2"))
          .attr("aria-label", "Preset")
          .value(name)
          .on("change", ({ value }) => PromptsMessage.PickedPreset({ name: value }))
          .children(
            ...(presets?.names ?? []).map((presetName) =>
              h.option.attr("value", presetName).children(presetName),
            ),
          ),
        h.button
          .class(cn(quietButton, "inline-flex items-center gap-1.5"))
          .attr("type", "button")
          .disabled(name === "")
          .on("click", PromptsMessage.ClickedAdd())
          .children(Icon(h, Plus, "size-4"), "Add prompt"),
        h.a
          .class(cn(quietButton, "inline-flex items-center gap-1.5"))
          .attr("href", assistantUrl())
          .children(Icon(h, WandSparkles, "size-3.5 text-primary"), "Assistant"),
      ),
      h.div.class(cn("flex flex-wrap items-center gap-2")).children(
        h.input
          .class(cn(input, "h-8 min-w-40 flex-1 text-xs"))
          .attrs({
            type: "search",
            placeholder: "Search prompts…",
            "aria-label": "Search prompts",
          })
          .value(model.search)
          .on("input", ({ value }) => PromptsMessage.UpdatedSearch({ text: value })),
        h.div
          .class(cn("flex items-center gap-1"))
          .children(
            filterButton(h, model.filter === "all", "All", "all"),
            filterButton(h, model.filter === "enabled", "On", "enabled"),
            filterButton(h, model.filter === "disabled", "Off", "disabled"),
          ),
      ),
      Note(h, model.error, "error"),
      Note(h, model.status),
      model.editing !== null && model.editing.identifier === "" && editorFor(h, model.editing),
      AsyncResult.isFailure(h.queries.preset)
        ? Note(h, "The preset did not load.", "error")
        : filtered.length === 0
          ? Note(
              h,
              AsyncResult.isSuccess(h.queries.preset)
                ? all.length === 0
                  ? "This preset has no prompts."
                  : "No prompts match this filter."
                : "Loading…",
            )
          : h.div.class(cn("-mx-2 flex flex-col")).children(
              ...filtered.flatMap(({ place, prompt }, index) => [
                Row(h, {
                  place,
                  prompt,
                  first: !canDrag || index === 0,
                  last: !canDrag || index === filtered.length - 1,
                  draggable: canDrag,
                  dragging: model.dragging === prompt.identifier,
                  confirmingDelete: model.confirmDelete === prompt.identifier,
                }),
                model.editing?.identifier === prompt.identifier && editorFor(h, model.editing),
              ]),
            ),
    ),
    Unsaved(h, { props: { dirty: model.editing !== null } }),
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

const blankDraft: Draft = {
  identifier: "",
  name: "",
  role: "system",
  content: "",
  injection_position: 0,
  injection_depth: "4",
  injection_order: "100",
  forbid_overrides: false,
};

const withField = (draft: Draft, field: DraftField, value: string): Draft => {
  if (field === "injection_position") return { ...draft, injection_position: whole(value) };
  return { ...draft, [field]: value };
};

/** The settings tab that orders, turns on and off, adds, deletes and edits the prompts of a preset. */
export const PromptsNoDeps = PromptsDef.make({
  init: () => ({
    order: null,
    saving: 0,
    editing: null,
    dragging: null,
    confirmDelete: null,
    filter: "all" as const,
    search: "",
    status: "",
    error: "",
  }),
  update: {
    PickedPreset: ($, { name }) =>
      $.evolve({
        order: null,
        editing: null,
        confirmDelete: null,
        status: "",
        error: "",
      }).run(PickPreset.make({ name })),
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
    StartedDrag: ($, { identifier }) =>
      $.model.dragging === null ? $.evolve({ dragging: identifier }) : $.model,
    DroppedOn: ($, { target }) => {
      const source = $.model.dragging;
      const preset = orUndefined($.queries.presets)?.active;
      if (source === null || preset === undefined || preset === null || source === target)
        return $.evolve({ dragging: null });
      const order = entriesOf(
        reordered(placesNow(orUndefined($.queries.preset), $.model.order), source, target),
      );
      return $.evolve({ dragging: null, order, saving: (n) => n + 1, status: "", error: "" }).run(
        SaveOrder.make({ preset, order }),
      );
    },
    EndedDrag: ($) => $.evolve({ dragging: null }),
    ClickedAdd: ($) =>
      $.evolve({ editing: blankDraft, confirmDelete: null, status: "", error: "" }),
    ClickedEdit: ($, { identifier }) => {
      const place = placesNow(orUndefined($.queries.preset), $.model.order).find(
        (place) => place.identifier === identifier,
      );
      return place?.prompt === undefined
        ? $.model
        : $.evolve({
            editing: draftOf(place.prompt),
            confirmDelete: null,
            status: "",
            error: "",
          });
    },
    ClickedDelete: ($, { identifier }) => {
      const preset = orUndefined($.queries.presets)?.active;
      if (preset === undefined || preset === null) return $.model;
      if ($.model.confirmDelete !== identifier)
        return $.evolve({ confirmDelete: identifier, status: "", error: "" });
      return $.evolve({
        confirmDelete: null,
        editing: (editing) => (editing?.identifier === identifier ? null : editing),
        status: "",
        error: "",
      }).run(DeletePrompt.make({ preset, identifier }));
    },
    UpdatedField: ($, { field, value }) =>
      $.evolve({ editing: (draft) => (draft === null ? null : withField(draft, field, value)) }),
    ToggledForbid: ($, { forbid }) =>
      $.evolve({
        editing: (draft) => (draft === null ? null : { ...draft, forbid_overrides: forbid }),
      }),
    UpdatedFilter: ($, { filter }) => $.evolve({ filter }),
    UpdatedSearch: ($, { text }) => $.evolve({ search: text }),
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
    SucceededPickPreset: ($, { name }) => $.evolve({ status: `Switched to ${name}.`, error: "" }),
    SucceededChangePrompt: ($, { name }) =>
      $.evolve({ editing: null, status: `${name} is saved.`, error: "" }),
    SucceededDeletePrompt: ($) => $.evolve({ status: "Prompt deleted.", error: "" }),
    FailedChangePrompt: ($, { reason }) => $.evolve({ error: reason }),
  },
  view,
});

export const Prompts = PromptsNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ListPresets.layer,
      ReadPreset.layer,
      PickPreset.layer,
      SaveOrder.layer,
      ChangePrompt.layer,
      DeletePrompt.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
