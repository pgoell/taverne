import type { Html } from "@effect/ui/html";
import { Check, ChevronDown, ChevronRight, ExternalLink, Pencil, RotateCcw } from "lucide";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { quietButton, saveButton } from "../../../components/ui/Panel.ts";
import { AssistantMessage } from "../actions.ts";
import {
  appliedKeysOf,
  type Choice,
  effectiveAfter,
  type ProposedField,
  remainingFieldsOf,
} from "../conversation.ts";
import { FieldBody, InlineEditor, PlainValue } from "./FieldView.ts";
import { isEmpty, labelOf, shownField } from "./format.ts";
import { headingOf, isNew, neededFieldsOf, nounOf, placeOf, type Target } from "./targets.ts";

type H = Html.H<AssistantMessage>;

/** Transient UI view state for proposal cards (not persisted in conversation JSON). */
export interface ProposalViewState {
  readonly editing: {
    readonly id: string;
    readonly key: string;
    readonly text: string;
  } | null;
  readonly finalViewKeys: ReadonlyArray<string>;
  readonly expandedFieldKeys: ReadonlyArray<string>;
  readonly expandedProposalIds: ReadonlyArray<string>;
}

const fieldTag = (id: string, key: string) => `${id}:${key}`;

const isTall = (text: string) => text.length > 500 || text.split("\n").length > 10;

const FieldHeader = (
  h: H,
  options: {
    readonly id: string;
    readonly key: string;
    readonly checked: boolean;
    readonly disabled: boolean;
    readonly alreadyApplied: boolean;
    readonly edited: boolean;
    readonly canToggleDiff: boolean;
    readonly showFinal: boolean;
    readonly canEdit: boolean;
  },
) =>
  h.div.class(cn("flex flex-wrap items-center justify-between gap-2")).children(
    h.label.class(cn("flex min-h-8 items-center gap-2 text-sm font-medium")).children(
      h.input
        .class(cn("size-4 accent-primary"))
        .attrs({ type: "checkbox" })
        .checked(options.checked)
        .disabled(options.disabled)
        .on("change", ({ checked }) =>
          AssistantMessage.ToggledField({ id: options.id, key: options.key, kept: checked }),
        ),
      labelOf(options.key),
      options.alreadyApplied &&
        h.span
          .class(cn("rounded-full bg-primary/15 px-2 py-0.5 text-[11px] text-primary"))
          .children("Applied"),
      options.edited &&
        h.span
          .class(cn("rounded-full bg-accent px-2 py-0.5 text-[11px] text-muted-foreground"))
          .children("Edited"),
    ),
    h.div.class(cn("flex items-center gap-1")).children(
      options.canToggleDiff &&
        h.button
          .class(
            cn(
              "inline-flex min-h-8 items-center rounded-md border border-border px-2.5 py-1 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:min-h-7 sm:px-2 sm:py-0.5",
            ),
          )
          .attr("type", "button")
          .on("click", AssistantMessage.ToggledDiffMode({ id: options.id, key: options.key }))
          .children(options.showFinal ? "Show diff" : "Final text"),
      options.canEdit &&
        h.button
          .class(
            cn(
              "inline-flex min-h-8 items-center gap-1 rounded-md px-2.5 py-1 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:min-h-7 sm:px-2 sm:py-0.5",
            ),
          )
          .attr("type", "button")
          .on("click", AssistantMessage.StartedEditField({ id: options.id, key: options.key }))
          .children(Icon(h, Pencil, "size-3"), "Edit"),
    ),
  );

const BeforeDetails = (h: H, field: ProposedField, area: Target["area"]) =>
  h.details
    .class(cn("text-sm text-muted-foreground"))
    .children(
      h.summary.class(cn("cursor-pointer select-none text-xs")).children("Before"),
      PlainValue(
        h,
        field.key,
        field.before,
        area,
        "mt-1 leading-6 break-words whitespace-pre-wrap",
      ),
    );

const fieldFlagsOf = (choice: Choice, field: ProposedField, ui: ProposalViewState) => {
  const id = choice.proposal.id;
  const tag = fieldTag(id, field.key);
  const kept = choice.kept.includes(field.key);
  const alreadyApplied = appliedKeysOf(choice).includes(field.key);
  const open = choice.standing === "open" && !alreadyApplied;
  const after = effectiveAfter(choice, field);
  const area = choice.proposal.target.area;
  const isEditing = ui.editing !== null && ui.editing.id === id && ui.editing.key === field.key;
  const isTextEdit =
    typeof field.before === "string" && typeof after === "string" && field.before !== "";
  const isListEdit = Array.isArray(after) && Array.isArray(field.before);
  const showFinal = ui.finalViewKeys.includes(tag);
  const expanded = ui.expandedFieldKeys.includes(tag);
  const clampable = !isEditing && isTall(shownField(field.key, after, area));
  const showBefore = !isEditing && !isTextEdit && !isListEdit && !isEmpty(field.before);
  return {
    id,
    kept,
    alreadyApplied,
    open,
    after,
    area,
    isEditing,
    isTextEdit,
    showFinal,
    expanded,
    clampable,
    showBefore,
  };
};

const FieldRow = (h: H, choice: Choice, field: ProposedField, ui: ProposalViewState) => {
  const f = fieldFlagsOf(choice, field, ui);
  return h.div
    .class(
      cn(
        "flex flex-col gap-2 rounded-lg border border-border bg-background/30 p-3 transition-opacity",
        !f.kept && !f.alreadyApplied && "opacity-50",
      ),
    )
    .children(
      FieldHeader(h, {
        id: f.id,
        key: field.key,
        checked: f.kept || f.alreadyApplied,
        disabled: !f.open || neededFieldsOf(choice.proposal.target).includes(field.key),
        alreadyApplied: f.alreadyApplied,
        edited: choice.edits !== undefined && Object.hasOwn(choice.edits, field.key),
        canToggleDiff: f.isTextEdit && !f.isEditing,
        showFinal: f.showFinal,
        canEdit: f.open && !f.isEditing,
      }),
      f.isEditing && ui.editing !== null
        ? InlineEditor(h, f.after, ui.editing.text)
        : FieldBody(h, choice, field, f.after, {
            open: f.open,
            showFinal: f.showFinal,
            clamped: f.clampable && !f.expanded,
          }),
      f.clampable &&
        h.button
          .class(
            cn("self-start py-1.5 text-xs text-primary underline underline-offset-2 sm:py-0.5"),
          )
          .attr("type", "button")
          .on("click", AssistantMessage.ToggledFieldExpand({ id: f.id, key: field.key }))
          .children(f.expanded ? "Show less" : "Show full field"),
      f.showBefore && BeforeDetails(h, field, f.area),
    );
};

const appliedNameOf = (choice: Choice): string | undefined => {
  const field = choice.proposal.fields.find((item) => item.key === "name");
  if (field === undefined || !appliedKeysOf(choice).includes("name")) return undefined;
  const value = effectiveAfter(choice, field);
  return typeof value === "string" ? value : undefined;
};

const ExpandToggle = (h: H, id: string, expanded: boolean) =>
  h.button
    .class(cn(quietButton, "h-9 px-2.5 text-xs sm:h-7 sm:px-2"))
    .attr("type", "button")
    .on("click", AssistantMessage.ToggledProposalExpand({ id }))
    .children(
      Icon(h, expanded ? ChevronDown : ChevronRight, "size-3.5"),
      expanded ? "Hide" : "Details",
    );

const AppliedOutcome = (h: H, choice: Choice, expanded: boolean) => {
  const target = choice.proposal.target;
  const place =
    choice.written === null
      ? undefined
      : placeOf(target, choice.proposal.title, choice.written, appliedNameOf(choice));
  const remaining = remainingFieldsOf(choice);
  const doneCount = appliedKeysOf(choice).length;
  return h.div.class(cn("flex flex-wrap items-center justify-between gap-2")).children(
    h.p.class(cn("flex flex-wrap items-center gap-2 text-sm text-primary")).children(
      Icon(h, Check, "size-4"),
      `Applied ${doneCount} ${doneCount === 1 ? "field" : "fields"}.`,
      place !== undefined &&
        h.a
          .class(cn("inline-flex items-center gap-1 underline underline-offset-2"))
          .attr("href", place.href)
          .children(place.label, Icon(h, ExternalLink, "size-3.5")),
    ),
    h.div.class(cn("flex items-center gap-1.5")).children(
      remaining.length > 0 &&
        !isNew(target) &&
        h.button
          .class(cn(quietButton, "h-9 px-2.5 text-xs sm:h-7 sm:px-2"))
          .attr("type", "button")
          .on("click", AssistantMessage.ClickedReopen({ id: choice.proposal.id }))
          .children(`Apply remaining (${remaining.length})`),
      ExpandToggle(h, choice.proposal.id, expanded),
    ),
  );
};

const DismissedOutcome = (h: H, id: string, expanded: boolean) =>
  h.div.class(cn("flex flex-wrap items-center justify-between gap-2")).children(
    h.p.class(cn("text-sm text-muted-foreground")).children("Dismissed."),
    h.div.class(cn("flex items-center gap-1.5")).children(
      h.button
        .class(cn(quietButton, "h-9 px-2.5 text-xs sm:h-7 sm:px-2"))
        .attr("type", "button")
        .on("click", AssistantMessage.ClickedReopen({ id }))
        .children(Icon(h, RotateCcw, "size-3"), "Undo"),
      ExpandToggle(h, id, expanded),
    ),
  );

const OpenOutcome = (h: H, choice: Choice) => {
  const target = choice.proposal.target;
  const selectable = remainingFieldsOf(choice).length;
  const label =
    choice.standing === "applying"
      ? "Applying…"
      : isNew(target)
        ? `Create ${nounOf(target)}`
        : `Apply ${choice.kept.length} of ${selectable}`;
  return h.div.class(cn("flex flex-wrap items-center justify-end gap-2")).children(
    h.button
      .class(quietButton)
      .attr("type", "button")
      .disabled(choice.standing === "applying")
      .on("click", AssistantMessage.ClickedDismiss({ id: choice.proposal.id }))
      .children("Dismiss"),
    h.button
      .class(saveButton)
      .attr("type", "button")
      .disabled(choice.standing === "applying" || choice.kept.length === 0)
      .on("click", AssistantMessage.ClickedApply({ id: choice.proposal.id }))
      .children(label),
  );
};

const Outcome = (h: H, choice: Choice, expanded: boolean) => {
  if (choice.standing === "applied") return AppliedOutcome(h, choice, expanded);
  if (choice.standing === "dismissed") return DismissedOutcome(h, choice.proposal.id, expanded);
  return OpenOutcome(h, choice);
};

/** A proposal: each field it changes, diffed and editable, to keep or apply. */
export const ProposalCard = (h: H, choice: Choice, ui: ProposalViewState) => {
  const proposal = choice.proposal;
  const heading = headingOf(proposal.target, proposal.title);
  const resolved = choice.standing === "applied" || choice.standing === "dismissed";
  const expanded = !resolved || ui.expandedProposalIds.includes(proposal.id);
  return h.section
    .class(
      cn(
        "flex flex-col gap-3 rounded-xl border bg-glass-strong p-3 sm:p-4",
        resolved ? "border-border/70" : "border-primary/30",
      ),
    )
    .attr("aria-label", heading)
    .children(
      h.header.children(
        h.h3.class(cn("min-w-0 break-words font-serif text-base")).children(heading),
        proposal.summary !== "" &&
          h.p.class(cn("mt-0.5 text-sm text-muted-foreground")).children(proposal.summary),
      ),
      expanded &&
        h.div
          .class(cn("flex flex-col gap-2.5"))
          .children(...proposal.fields.map((field) => FieldRow(h, choice, field, ui))),
      choice.error !== "" &&
        h.p.class(cn("text-sm text-destructive")).attr("role", "alert").children(choice.error),
      Outcome(h, choice, expanded),
    );
};
