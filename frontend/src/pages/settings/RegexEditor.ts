import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AlertTriangle, FlaskConical, Pencil, Plus, Trash2, X } from "lucide";
import type { Display_ManagedScript } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { input, Note, quietButton, saveButton } from "../../components/ui/Panel.ts";
import { SettingsTag } from "../../queries/tags.ts";
import { display, regexProblem } from "../chat/messages/prose/scripts/display.ts";

const Draft = Schema.Struct({
  id: Schema.NullOr(Schema.String),
  name: Schema.String,
  find: Schema.String,
  replace: Schema.String,
  placement: Schema.Array(Schema.Number),
  markdownOnly: Schema.Boolean,
  promptOnly: Schema.Boolean,
  disabled: Schema.Boolean,
});
type Draft = typeof Draft.Type;

const emptyDraft = (): Draft => ({
  id: null,
  name: "",
  find: "",
  replace: "",
  placement: [2],
  markdownOnly: true,
  promptOnly: false,
  disabled: false,
});

const draftFrom = (script: Display_ManagedScript): Draft => ({
  id: script.id,
  name: script.name,
  find: script.find,
  replace: script.replace,
  placement: script.placement.length > 0 ? [...script.placement] : [2],
  markdownOnly: script.markdown_only,
  promptOnly: script.prompt_only,
  disabled: script.disabled,
});

const RegexEditorMessage = UiSchema.TaggedEnum({
  ClickedNew: {},
  ClickedEdit: { id: Schema.String },
  ClickedCancel: {},
  UpdatedField: { key: Schema.Literals(["name", "find", "replace"]), value: Schema.String },
  ToggledPlacement: { place: Schema.Number, on: Schema.Boolean },
  PickedScope: { scope: Schema.Literals(["display", "prompt", "stored"]) },
  ClickedSave: {},
  ClickedDelete: { id: Schema.String },
  UpdatedSample: { text: Schema.String },
  SucceededChange: {},
  FailedChange: { reason: Schema.String },
});
type RegexEditorMessage = typeof RegexEditorMessage.Type;

class SaveRegexScript extends Command.Service<SaveRegexScript>()("settings/SaveRegexScript", {
  args: { draft: Draft },
  success: RegexEditorMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ draft }) => {
        const payload = {
          name: draft.name,
          find: draft.find,
          replace: draft.replace,
          placement: draft.placement,
          disabled: draft.disabled,
          markdown_only: draft.markdownOnly,
          prompt_only: draft.promptOnly,
        };
        const run =
          draft.id === null
            ? withReason(taverne.createRegexScript({ payload }))
            : withReason(taverne.updateRegexScript(draft.id, { payload }));
        return run.pipe(
          Effect.match({
            onSuccess: () => RegexEditorMessage.SucceededChange(),
            onFailure: (reason) => RegexEditorMessage.FailedChange({ reason }),
          }),
        );
      };
    }),
  );
}

class DeleteRegexScript extends Command.Service<DeleteRegexScript>()("settings/DeleteRegexScript", {
  args: { id: Schema.String },
  success: RegexEditorMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ id }) =>
        withReason(taverne.deleteRegexScript(id, undefined)).pipe(
          Effect.match({
            onSuccess: () => RegexEditorMessage.SucceededChange(),
            onFailure: (reason) => RegexEditorMessage.FailedChange({ reason }),
          }),
        );
    }),
  );
}

const ScriptProp = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  find: Schema.String,
  replace: Schema.String,
  placement: Schema.Array(Schema.Number),
  disabled: Schema.Boolean,
  markdown_only: Schema.Boolean,
  prompt_only: Schema.Boolean,
});

const RegexEditorDef = Html.component({
  name: "RegexEditor",
  props: Schema.Struct({ scripts: Schema.Array(ScriptProp) }),
  model: Schema.Struct({
    draft: Schema.NullOr(Draft),
    sample: Schema.String,
    confirmingDelete: Schema.NullOr(Schema.String),
    error: Schema.String,
  }),
  message: RegexEditorMessage,
});

type H = Html.H<RegexEditorMessage>;

const placements: ReadonlyArray<readonly [number, string]> = [
  [1, "User input"],
  [2, "AI output"],
  [6, "Reasoning"],
];

const scopeOf = (draft: Draft): "display" | "prompt" | "stored" =>
  draft.markdownOnly ? "display" : draft.promptOnly ? "prompt" : "stored";

const testOutput = (
  draft: Draft,
  sample: string,
): { readonly result: string; readonly error: string | undefined } => {
  if (draft.find.trim() === "") return { result: sample, error: undefined };
  const issue = regexProblem(draft.find);
  if (issue !== undefined) return { result: sample, error: issue };
  const result = display(
    sample,
    {
      scripts: [
        {
          id: "preview",
          name: draft.name || "preview",
          find: draft.find,
          replace: draft.replace,
          trim: [],
          placement: draft.placement.length > 0 ? draft.placement : [2],
          substitute: "none",
        },
      ],
      char: "Character",
      user: "User",
    },
    { placement: (draft.placement[0] as 1 | 2 | 6 | undefined) ?? 2, depth: undefined },
  );
  return { result, error: undefined };
};

const EditorForm = (h: H, draft: Draft, sample: string) => {
  const preview = testOutput(draft, sample);
  return h.div
    .class(cn("flex flex-col gap-3 rounded-lg border border-border bg-black/20 p-3.5"))
    .children(
      h.div.class(cn("flex items-center gap-2")).children(
        h.span
          .class(cn("text-sm font-medium"))
          .children(draft.id === null ? "New regex script" : "Edit regex script"),
        h.button
          .class(
            cn(
              "ml-auto flex size-9 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground sm:size-7",
            ),
          )
          .attrs({ type: "button", "aria-label": "Cancel editing" })
          .on("click", RegexEditorMessage.ClickedCancel())
          .children(Icon(h, X, "size-4")),
      ),
      h.div.class(cn("grid gap-3 sm:grid-cols-2")).children(
        h.label.class(cn("flex flex-col gap-1")).children(
          h.span.class(cn("text-xs font-medium text-muted-foreground")).children("Name"),
          h.input
            .class(input)
            .attrs({ placeholder: "Strip OOC notes" })
            .value(draft.name)
            .on("input", ({ value }) => RegexEditorMessage.UpdatedField({ key: "name", value })),
        ),
        h.label.class(cn("flex flex-col gap-1")).children(
          h.span.class(cn("text-xs font-medium text-muted-foreground")).children("Scope"),
          h.select
            .class(input)
            .value(scopeOf(draft))
            .on("change", ({ value }) =>
              RegexEditorMessage.PickedScope({ scope: value as "display" | "prompt" | "stored" }),
            )
            .children(
              h.option.attr("value", "display").children("Display only (markdownOnly)"),
              h.option.attr("value", "prompt").children("Prompt only (promptOnly)"),
              h.option.attr("value", "stored").children("Stored + display"),
            ),
        ),
      ),
      h.label.class(cn("flex flex-col gap-1")).children(
        h.span.class(cn("text-xs font-medium text-muted-foreground")).children("Find regex"),
        h.input
          .class(cn(input, "font-mono text-base sm:text-xs"))
          .attrs({ placeholder: "/\\(OOC:.*?\\)/gi" })
          .value(draft.find)
          .on("input", ({ value }) => RegexEditorMessage.UpdatedField({ key: "find", value })),
      ),
      h.label.class(cn("flex flex-col gap-1")).children(
        h.span.class(cn("text-xs font-medium text-muted-foreground")).children("Replace with"),
        h.textarea
          .class(cn(input, "h-auto min-h-16 resize-y py-2 font-mono text-base sm:text-xs"))
          .attrs({ rows: "2", placeholder: "$1 or empty to remove" })
          .value(draft.replace)
          .on("input", ({ value }) => RegexEditorMessage.UpdatedField({ key: "replace", value })),
      ),
      h.div.class(cn("flex flex-wrap items-center gap-x-4 gap-y-1")).children(
        ...placements.map(([place, label]) =>
          h.label.class(cn("flex min-h-9 cursor-pointer items-center gap-2 text-xs")).children(
            h.input
              .class(cn("size-4 accent-(--primary) sm:size-3.5"))
              .attr("type", "checkbox")
              .checked(draft.placement.includes(place))
              .on("change", ({ checked }) =>
                RegexEditorMessage.ToggledPlacement({ place, on: checked }),
              ),
            label,
          ),
        ),
      ),
      h.div.class(cn("flex flex-col gap-2 border-t border-border pt-3")).children(
        h.div
          .class(cn("flex items-center gap-1.5 text-xs font-medium text-muted-foreground"))
          .children(Icon(h, FlaskConical, "size-3.5 text-primary"), "Live tester"),
        h.textarea
          .class(cn(input, "h-auto min-h-14 resize-y py-1.5 font-mono text-base sm:text-xs"))
          .attrs({ rows: "2", placeholder: "Paste sample text to test this regex…" })
          .value(sample)
          .on("input", ({ value }) => RegexEditorMessage.UpdatedSample({ text: value })),
        preview.error !== undefined
          ? h.p
              .class(cn("flex items-center gap-1.5 text-xs text-destructive"))
              .children(Icon(h, AlertTriangle, "size-3.5"), preview.error)
          : sample !== "" &&
              h.pre
                .class(
                  cn(
                    "max-h-32 overflow-auto rounded-md border border-border bg-black/30 p-2 font-mono text-xs break-words whitespace-pre-wrap text-foreground/90",
                  ),
                )
                .children(preview.result === "" ? "(empty output)" : preview.result),
      ),
      h.div.class(cn("flex justify-end gap-2")).children(
        h.button
          .class(quietButton)
          .attr("type", "button")
          .on("click", RegexEditorMessage.ClickedCancel())
          .children("Cancel"),
        h.button
          .class(saveButton)
          .attr("type", "button")
          .disabled(draft.name.trim() === "" || draft.find.trim() === "")
          .on("click", RegexEditorMessage.ClickedSave())
          .children(draft.id === null ? "Add script" : "Save changes"),
      ),
    );
};

/** Inline create/edit/delete manager and live tester for global regex scripts. */
export const RegexEditorNoDeps = RegexEditorDef.make({
  init: () => ({ draft: null, sample: "", confirmingDelete: null, error: "" }),
  update: {
    ClickedNew: ($) => $.evolve({ draft: emptyDraft(), confirmingDelete: null, error: "" }),
    ClickedEdit: ($, { id }) => {
      const found = $.props.scripts.find((script) => script.id === id);
      return found === undefined
        ? $.model
        : $.evolve({ draft: draftFrom(found), confirmingDelete: null, error: "" });
    },
    ClickedCancel: ($) => $.evolve({ draft: null, confirmingDelete: null, error: "" }),
    UpdatedField: ($, { key, value }) =>
      $.evolve({ draft: (draft) => (draft === null ? null : { ...draft, [key]: value }) }),
    ToggledPlacement: ($, { place, on }) =>
      $.evolve({
        draft: (draft) => {
          if (draft === null) return null;
          const next = on
            ? [...new Set([...draft.placement, place])]
            : draft.placement.filter((p) => p !== place);
          return { ...draft, placement: next };
        },
      }),
    PickedScope: ($, { scope }) =>
      $.evolve({
        draft: (draft) =>
          draft === null
            ? null
            : {
                ...draft,
                markdownOnly: scope === "display",
                promptOnly: scope === "prompt",
              },
      }),
    ClickedSave: ($) =>
      $.model.draft === null
        ? $.model
        : $.evolve({ error: "" }).run(SaveRegexScript.make({ draft: $.model.draft })),
    ClickedDelete: ($, { id }) =>
      $.model.confirmingDelete === id
        ? $.evolve({ confirmingDelete: null, error: "" }).run(DeleteRegexScript.make({ id }))
        : $.evolve({ confirmingDelete: id, error: "" }),
    UpdatedSample: ($, { text }) => $.evolve({ sample: text }),
    SucceededChange: ($) => $.evolve({ draft: null, confirmingDelete: null, error: "" }),
    FailedChange: ($, { reason }) => $.evolve({ error: reason }),
  },
  view: (h, model) =>
    h.div.class(cn("flex flex-col gap-3")).children(
      Note(h, model.error, "error"),
      model.draft === null
        ? h.div.class(cn("flex flex-wrap items-center gap-2")).children(
            h.button
              .class(
                cn(
                  "inline-flex h-10 items-center gap-1.5 rounded-md bg-primary px-3 text-xs font-semibold text-primary-foreground transition-colors hover:bg-primary/90 sm:h-8",
                ),
              )
              .attr("type", "button")
              .on("click", RegexEditorMessage.ClickedNew())
              .children(Icon(h, Plus, "size-3.5"), "New regex script"),
            ...h.props.scripts.map((script) => {
              const confirming = model.confirmingDelete === script.id;
              return h.span
                .class(
                  cn(
                    "inline-flex max-w-full items-center gap-1 rounded-md border border-border bg-black/15 py-0.5 pr-1 pl-2.5 text-xs text-muted-foreground",
                  ),
                )
                .children(
                  h.span.class(cn("max-w-36 truncate")).children(script.name || script.id),
                  h.button
                    .class(
                      cn(
                        "flex size-8 items-center justify-center rounded hover:bg-accent hover:text-foreground sm:size-6",
                      ),
                    )
                    .attrs({
                      type: "button",
                      "aria-label": `Edit ${script.name || script.id}`,
                      title: "Edit",
                    })
                    .on("click", RegexEditorMessage.ClickedEdit({ id: script.id }))
                    .children(Icon(h, Pencil, "size-3.5 sm:size-3")),
                  h.button
                    .class(
                      cn(
                        "inline-flex h-8 min-w-8 items-center justify-center rounded px-1.5 hover:bg-destructive/15 hover:text-destructive sm:h-6 sm:min-w-6",
                        confirming && "bg-destructive/15 font-medium text-destructive",
                      ),
                    )
                    .attrs({
                      type: "button",
                      "aria-label": confirming
                        ? `Confirm delete ${script.name || script.id}`
                        : `Delete ${script.name || script.id}`,
                      title: confirming ? "Click again to delete" : "Delete",
                    })
                    .on("click", RegexEditorMessage.ClickedDelete({ id: script.id }))
                    .children(confirming ? "Confirm" : Icon(h, Trash2, "size-3.5 sm:size-3")),
                );
            }),
          )
        : EditorForm(h, model.draft, model.sample),
    ),
});

export const RegexEditor = RegexEditorNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(SaveRegexScript.layer, DeleteRegexScript.layer).pipe(
      Layer.provide(Taverne.layer()),
    ),
  ),
);
