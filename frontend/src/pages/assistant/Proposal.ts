import type { Html } from "@effect/ui/html";
import { Check, ExternalLink } from "lucide";
import { cn } from "../../components/ui/cn.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { quietButton, saveButton } from "../../components/ui/Panel.ts";
import { AppRoute } from "../../routes.ts";
import { AssistantMessage } from "./actions.ts";
import { type Choice, labelOf, type ProposedField, shownValue } from "./conversation.ts";

type H = Html.H<AssistantMessage>;

const Value = (h: H, field: ProposedField, value: ProposedField["after"], className: string) =>
  Array.isArray(value) && field.key !== "tags"
    ? h.ol
        .class(cn("flex flex-col gap-2", className))
        .children(
          ...value.map((item, at) =>
            h.li
              .class(cn("border-l-2 border-primary/40 pl-3"))
              .children(
                h.span
                  .class(cn("block text-xs text-muted-foreground"))
                  .children(`${at + 1} of ${value.length}`),
                shownValue(item),
              ),
          ),
        )
    : h.p
        .class(cn(className))
        .children(Array.isArray(value) ? value.join(", ") : shownValue(value));

const empty = (value: ProposedField["before"]) =>
  value === "" || value === null || (Array.isArray(value) && value.length === 0);

const FieldRow = (h: H, choice: Choice, field: ProposedField) => {
  const id = choice.proposal.id;
  const kept = choice.kept.includes(field.key);
  const open = choice.standing === "open";
  return h.div
    .class(
      cn(
        "flex flex-col gap-2 rounded-lg border border-border bg-background/30 p-3 transition-opacity",
        !kept && "opacity-50",
      ),
    )
    .children(
      h.label.class(cn("flex items-center gap-2 text-sm font-medium")).children(
        h.input
          .class(cn("size-4 accent-primary"))
          .attrs({ type: "checkbox" })
          .checked(kept)
          .disabled(!open)
          .on("change", ({ checked }) =>
            AssistantMessage.ToggledField({ id, key: field.key, kept: checked }),
          ),
        labelOf(field.key),
      ),
      Value(h, field, field.after, "text-sm leading-6 break-words whitespace-pre-wrap"),
      !empty(field.before) &&
        h.details
          .class(cn("text-sm text-muted-foreground"))
          .children(
            h.summary.class(cn("cursor-pointer select-none text-xs")).children("Before"),
            Value(h, field, field.before, "mt-1 leading-6 break-words whitespace-pre-wrap"),
          ),
    );
};

const Outcome = (h: H, choice: Choice) => {
  switch (choice.standing) {
    case "applied":
      return h.p.class(cn("flex flex-wrap items-center gap-2 text-sm text-primary")).children(
        Icon(h, Check, "size-4"),
        `Applied ${choice.kept.length} ${choice.kept.length === 1 ? "field" : "fields"}.`,
        choice.written !== null &&
          h.a
            .class(cn("inline-flex items-center gap-1 underline underline-offset-2"))
            .attr("href", AppRoute.print(AppRoute.Character({ params: { card: choice.written } })))
            .children(
              `Open ${choice.proposal.title || choice.written}`,
              Icon(h, ExternalLink, "size-3.5"),
            ),
      );
    case "dismissed":
      return h.p.class(cn("text-sm text-muted-foreground")).children("Dismissed.");
    default:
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
          .children(
            choice.standing === "applying"
              ? "Applying…"
              : choice.proposal.target.card === undefined
                ? "Create character"
                : `Apply ${choice.kept.length} of ${choice.proposal.fields.length}`,
          ),
      );
  }
};

/** A proposal: each field it changes, to keep or not, and applying the ones kept. */
export const ProposalCard = (h: H, choice: Choice) => {
  const proposal = choice.proposal;
  const heading =
    proposal.target.card === undefined
      ? `New character${proposal.title === "" ? "" : `: ${proposal.title}`}`
      : `Changes to ${proposal.title || proposal.target.card}`;
  return h.section
    .class(cn("flex flex-col gap-3 rounded-xl border border-primary/30 bg-glass-strong p-3 sm:p-4"))
    .attr("aria-label", heading)
    .children(
      h.header.children(
        h.h3.class(cn("font-serif text-base")).children(heading),
        proposal.summary !== "" &&
          h.p.class(cn("mt-0.5 text-sm text-muted-foreground")).children(proposal.summary),
      ),
      ...proposal.fields.map((field) => FieldRow(h, choice, field)),
      choice.error !== "" &&
        h.p.class(cn("text-sm text-destructive")).attr("role", "alert").children(choice.error),
      Outcome(h, choice),
    );
};
