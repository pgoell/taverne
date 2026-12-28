import type { Html } from "@effect/ui/html";
import { Schema } from "effect";
import { cn } from "../../../components/ui/cn.ts";
import { input, quietButton, Switch, saveButton } from "../../../components/ui/Panel.ts";

export const Draft = Schema.Struct({
  /** Empty string when creating a new prompt rather than editing an existing one. */
  identifier: Schema.String,
  name: Schema.String,
  role: Schema.String,
  content: Schema.String,
  injection_position: Schema.Number,
  injection_depth: Schema.String,
  injection_order: Schema.String,
  forbid_overrides: Schema.Boolean,
});
export type Draft = typeof Draft.Type;

export const DraftField = Schema.Literals([
  "name",
  "role",
  "content",
  "injection_position",
  "injection_depth",
  "injection_order",
]);
export type DraftField = typeof DraftField.Type;

const roles = ["system", "user", "assistant"] as const;
const field = cn("flex flex-col gap-1.5 text-sm font-medium");
const select = cn(input, "px-2");

/** Rough character-based token estimate for quick sizing in the prompt editor. */
export const approxTokens = (text: string) =>
  text.trim() === "" ? 0 : Math.max(1, Math.ceil(text.length / 4));

export const PromptEditor = <M>(
  h: Html.H<M>,
  options: {
    readonly draft: Draft;
    readonly onField: (field: DraftField, value: string) => M;
    readonly onForbid: (forbid: boolean) => M;
    readonly onCancel: M;
    readonly onSubmit: M;
  },
) => {
  const { draft } = options;
  const creating = draft.identifier === "";
  return h.form
    .class(
      cn("my-1 flex flex-col gap-3 rounded-lg border border-primary/30 bg-black/20 p-3 sm:p-4"),
    )
    .on("submit", options.onSubmit)
    .children(
      h.div.class(cn("grid gap-3 sm:grid-cols-[1fr_10rem]")).children(
        h.label.class(field).children(
          "Name",
          h.input
            .class(input)
            .attrs({ placeholder: "e.g. Writing style" })
            .value(draft.name)
            .on("input", ({ value }) => options.onField("name", value)),
        ),
        h.label.class(field).children(
          "Role",
          h.select
            .class(select)
            .value(draft.role)
            .on("change", ({ value }) => options.onField("role", value))
            .children(...roles.map((role) => h.option.attr("value", role).children(role))),
        ),
      ),
      h.label.class(field).children(
        h.span
          .class(cn("flex items-baseline justify-between"))
          .children(
            "Content",
            h.span
              .class(cn("text-xs font-normal text-muted-foreground tabular-nums"))
              .children(`~${approxTokens(draft.content)} tokens`),
          ),
        h.textarea
          .class(cn(input, "h-auto min-h-40 py-2 font-mono text-[13px] leading-6"))
          .attrs({ rows: "8", placeholder: "Macros such as {{char}} and {{user}} work here." })
          .value(draft.content)
          .on("input", ({ value }) => options.onField("content", value)),
      ),
      h.div.class(cn("grid grid-cols-2 gap-3 sm:grid-cols-[1fr_7rem_7rem]")).children(
        h.label.class(cn(field, "col-span-2 sm:col-span-1")).children(
          "Place",
          h.select
            .class(select)
            .value(String(draft.injection_position))
            .on("change", ({ value }) => options.onField("injection_position", value))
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
              .on("input", ({ value }) => options.onField("injection_depth", value)),
          ),
        draft.injection_position === 1 &&
          h.label.class(field).children(
            "Order",
            h.input
              .class(input)
              .attrs({ type: "number", inputmode: "numeric" })
              .value(draft.injection_order)
              .on("input", ({ value }) => options.onField("injection_order", value)),
          ),
      ),
      h.div
        .class(cn("flex items-center gap-3"))
        .children(
          Switch(
            h,
            draft.forbid_overrides,
            "Forbid character card overrides",
            options.onForbid(!draft.forbid_overrides),
          ),
          h.div
            .class(cn("text-xs text-muted-foreground"))
            .children(
              h.div.class(cn("text-sm font-medium text-foreground")).children("Forbid overrides"),
              "Prevent a character card from replacing this prompt.",
            ),
        ),
      h.div.class(cn("flex items-center justify-end gap-2")).children(
        h.button
          .class(quietButton)
          .attr("type", "button")
          .on("click", options.onCancel)
          .children("Cancel"),
        h.button
          .class(saveButton)
          .attr("type", "submit")
          .disabled(draft.name.trim() === "")
          .children(creating ? "Create prompt" : "Save prompt"),
      ),
    );
};
