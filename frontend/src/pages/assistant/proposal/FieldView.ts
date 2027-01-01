import type { Html } from "@effect/ui/html";
import type { Schema } from "effect";
import { AlertTriangle } from "lucide";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { input, quietButton, saveButton } from "../../../components/ui/Panel.ts";
import { AssistantMessage } from "../actions.ts";
import type { Choice, ProposedField } from "../conversation.ts";
import { diffList, diffText } from "./diff.ts";
import { isEmpty, isLong, shownField, shownValue } from "./format.ts";
import type { Target } from "./targets.ts";

type H = Html.H<AssistantMessage>;

/** Serializes a field value into editable text for the inline field editor. */
export const formatForEdit = (value: Schema.Json): string => {
  if (typeof value === "string") return value;
  if (Array.isArray(value)) {
    return isLong(value)
      ? value.map((item) => String(item)).join("\n\n---\n\n")
      : value.map((item) => String(item)).join(", ");
  }
  return String(value);
};

/** Parses inline editor text back into the field's JSON type. */
export const parseEditedValue = (original: Schema.Json, text: string): Schema.Json => {
  if (typeof original === "string") return text;
  if (typeof original === "boolean") {
    const clean = text.trim().toLowerCase();
    return clean === "true" || clean === "on" || clean === "1" || clean === "yes";
  }
  if (typeof original === "number") {
    const parsed = Number(text.trim());
    return Number.isFinite(parsed) ? parsed : original;
  }
  if (Array.isArray(original)) {
    const numeric = original.length > 0 && original.every((item) => typeof item === "number");
    const parts = isLong(original)
      ? text
          .split(/\n\s*---\s*\n/)
          .map((part) => part.trim())
          .filter((part) => part !== "")
      : text
          .split(",")
          .map((part) => part.trim())
          .filter((part) => part !== "");
    return numeric
      ? parts.map((part) => Number(part)).filter((num) => Number.isFinite(num))
      : parts;
  }
  return text;
};

/** Renders a plain field value (numbered blocks for long lists, text otherwise). */
export const PlainValue = (
  h: H,
  key: string,
  value: Schema.Json,
  area: Target["area"],
  className: string,
) =>
  Array.isArray(value) && isLong(value)
    ? h.ol
        .class(cn("flex flex-col gap-2", className))
        .children(
          ...value.map((item, at) =>
            h.li
              .class(cn("rounded-md border border-border bg-black/15 px-3 py-2"))
              .children(
                h.span
                  .class(cn("block text-xs text-muted-foreground"))
                  .children(`${at + 1} of ${value.length}`),
                shownValue(item),
              ),
          ),
        )
    : h.p.class(cn(className)).children(shownField(key, value, area));

const EmptyBadge = (h: H, clears: boolean) =>
  h.p
    .class(cn("text-xs italic text-muted-foreground"))
    .children(clears ? "(empty — clears this field)" : "(empty)");

const TextDiffView = (h: H, before: string, after: string) =>
  h.p
    .class(cn("text-sm leading-6 break-words whitespace-pre-wrap"))
    .children(
      ...diffText(before, after).map((seg) =>
        seg.kind === "same"
          ? seg.text
          : seg.kind === "add"
            ? h.ins
                .class(cn("rounded-xs bg-positive/20 px-0.5 text-positive no-underline"))
                .children(seg.text)
            : h.del
                .class(cn("rounded-xs bg-destructive/20 px-0.5 text-destructive/90 line-through"))
                .children(seg.text),
      ),
    );

const ListDiffView = (
  h: H,
  choice: Choice,
  field: ProposedField,
  after: ReadonlyArray<Schema.Json>,
  open: boolean,
) => {
  const before = Array.isArray(field.before) ? field.before : [];
  const diff = diffList(before, after);
  const area = choice.proposal.target.area;
  const longItems = isLong(before) || isLong(after);
  return h.div.class(cn("flex flex-col gap-2")).children(
    diff.removedCount > 0 &&
      h.div
        .class(
          cn(
            "flex flex-wrap items-center justify-between gap-2 rounded-md border border-dialogue/40 bg-dialogue/10 px-2.5 py-1.5 text-xs text-dialogue",
          ),
        )
        .children(
          h.span
            .class(cn("inline-flex items-center gap-1.5"))
            .children(
              Icon(h, AlertTriangle, "size-3.5 shrink-0"),
              `Removes ${diff.removedCount} existing ${diff.removedCount === 1 ? "item" : "items"}`,
            ),
          open &&
            h.button
              .class(
                cn(
                  "h-9 rounded-md border border-dialogue/40 bg-dialogue/15 px-2.5 text-xs font-medium text-foreground transition-colors hover:bg-dialogue/25 sm:h-7",
                ),
              )
              .attr("type", "button")
              .on(
                "click",
                AssistantMessage.KeptExistingListItems({
                  id: choice.proposal.id,
                  key: field.key,
                }),
              )
              .children("Keep existing items"),
        ),
    longItems
      ? h.ul
          .class(cn("flex flex-col gap-2 text-sm leading-6"))
          .children(
            ...diff.items.map((item) =>
              h.li
                .class(
                  cn(
                    "rounded-md border px-3 py-2 break-words whitespace-pre-wrap",
                    item.kind === "add" && "border-positive/40 bg-positive/10",
                    item.kind === "del" &&
                      "border-destructive/40 bg-destructive/10 text-muted-foreground line-through",
                    item.kind === "same" && "border-border bg-black/10 text-muted-foreground",
                  ),
                )
                .children(
                  h.span
                    .class(cn("mb-0.5 block text-[11px] font-medium uppercase tracking-wide"))
                    .children(
                      item.kind === "add" ? "Added" : item.kind === "del" ? "Removed" : "Kept",
                    ),
                  shownValue(item.value),
                ),
            ),
          )
      : h.div
          .class(cn("flex flex-wrap gap-1.5 text-xs"))
          .children(
            ...diff.items.map((item) =>
              h.span
                .class(
                  cn(
                    "inline-flex items-center gap-1 rounded-full border px-2 py-0.5",
                    item.kind === "add" && "border-positive/40 bg-positive/15 text-positive",
                    item.kind === "del" &&
                      "border-destructive/40 bg-destructive/15 text-destructive line-through",
                    item.kind === "same" && "border-border bg-black/20 text-muted-foreground",
                  ),
                )
                .children(
                  item.kind === "add" ? "+" : item.kind === "del" ? "−" : "",
                  shownField(field.key, item.value, area),
                ),
            ),
          ),
  );
};

/** Inline editor for tweaking a proposed field value before apply. */
export const InlineEditor = (h: H, value: Schema.Json, draft: string) =>
  h.div.class(cn("flex flex-col gap-2")).children(
    typeof value === "boolean"
      ? h.label.class(cn("inline-flex min-h-9 cursor-pointer items-center gap-2 text-sm")).children(
          h.input
            .class(cn("size-4 accent-(--primary)"))
            .attr("type", "checkbox")
            .checked(draft === "true")
            .on("change", ({ checked }) =>
              AssistantMessage.UpdatedEditDraft({ text: checked ? "true" : "false" }),
            ),
          draft === "true" ? "On" : "Off",
        )
      : h.textarea
          .class(cn(input, "h-auto min-h-20 py-2 text-base leading-6 sm:text-sm"))
          .attrs({
            rows: String(Math.min(12, Math.max(3, draft.split("\n").length + 1))),
            "aria-label": "Edit field value",
          })
          .value(draft)
          .on("input", ({ value: next }) => AssistantMessage.UpdatedEditDraft({ text: next })),
    Array.isArray(value) &&
      h.p
        .class(cn("text-xs text-muted-foreground"))
        .children(
          isLong(value)
            ? "Separate items with a line containing ---"
            : "Separate items with commas",
        ),
    h.div
      .class(cn("flex justify-end gap-2"))
      .children(
        h.button
          .class(cn(quietButton, "h-9 px-3 text-xs sm:h-7 sm:px-2.5"))
          .attr("type", "button")
          .on("click", AssistantMessage.CancelledEditField())
          .children("Cancel"),
        h.button
          .class(cn(saveButton, "h-9 px-3 text-xs sm:h-7 sm:px-2.5"))
          .attr("type", "button")
          .on("click", AssistantMessage.SavedEditField())
          .children("Save edit"),
      ),
  );

/** Renders the diff, list diff, empty badge, or plain value of a proposed field. */
export const FieldBody = (
  h: H,
  choice: Choice,
  field: ProposedField,
  after: Schema.Json,
  options: { readonly open: boolean; readonly showFinal: boolean; readonly clamped: boolean },
) => {
  const area = choice.proposal.target.area;
  const isTextEdit =
    typeof field.before === "string" && typeof after === "string" && field.before !== "";
  const isListEdit = Array.isArray(after) && Array.isArray(field.before);
  const content = isEmpty(after)
    ? EmptyBadge(h, !isEmpty(field.before))
    : isListEdit
      ? ListDiffView(h, choice, field, after, options.open)
      : isTextEdit && !options.showFinal
        ? TextDiffView(h, field.before, after)
        : PlainValue(
            h,
            field.key,
            after,
            area,
            "text-sm leading-6 break-words whitespace-pre-wrap",
          );
  return h.div.class(cn(options.clamped && "max-h-72 overflow-hidden")).children(content);
};
