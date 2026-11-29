import type { View } from "@effect/ui";
import type { Html } from "@effect/ui/html";
import { ChevronDown, ChevronUp, Pencil, Plus, Trash2, X, Zap } from "lucide";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { input, quietButton, saveButton } from "../../../components/ui/Panel.ts";
import type { QuickReplySet, Reply } from "../../../queries/extensions/quickReplies/Set.ts";
import { TRANSPARENT } from "../../../queries/extensions/quickReplies/Set.ts";
import { QuickRepliesMessage } from "./actions.ts";
import { type ReplyFlag, runsItself, type SetFlag } from "./sets.ts";

type H = Html.H<QuickRepliesMessage>;

const iconButton = cn(
  "flex size-9 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:opacity-30",
);

const Check = (h: H, label: string, on: boolean, message: (checked: boolean) => unknown) =>
  h.label.class(cn("flex min-h-9 cursor-pointer items-center gap-2 text-sm")).children(
    h.input
      .class(cn("size-4 shrink-0 accent-primary"))
      .attr("type", "checkbox")
      .checked(on)
      .on("change", ({ checked }) => message(checked) as QuickRepliesMessage),
    h.span.class(cn("text-muted-foreground")).children(label),
  );

const Field = <C extends View.Children<QuickRepliesMessage>>(h: H, label: string, children: C) =>
  h.label
    .class(cn("flex flex-col gap-1"))
    .children(h.span.class(cn("text-xs text-muted-foreground")).children(label), children);

const setFlags: ReadonlyArray<readonly [SetFlag, string]> = [
  ["disableSend", "Only fill the composer, never send"],
  ["injectInput", "Take in what the composer already holds"],
  ["placeBeforeInput", "Put the reply before that text"],
  ["onlyBorderColor", "Colour only the button's border"],
];

const triggers: ReadonlyArray<readonly [ReplyFlag, string]> = [
  ["executeOnStartup", "On startup"],
  ["executeOnUser", "After a user message"],
  ["executeOnAi", "After a reply"],
  ["executeOnChatChange", "When the chat changes"],
  ["executeOnGroupMemberDraft", "On a group member's turn"],
  ["executeOnNewChat", "On a new chat"],
  ["executeBeforeGeneration", "Before a prompt is built"],
];

const text = (
  h: H,
  at: number,
  field: "label" | "title" | "icon" | "automationId",
  value: string,
) =>
  h.input
    .class(input)
    .value(value)
    .on("input", ({ value: typed }) =>
      QuickRepliesMessage.UpdatedReplyText({ at, field, text: typed }),
    );

const ContextLinks = (h: H, reply: Reply, at: number, names: ReadonlyArray<string>) => {
  const spare = names.filter((name) => !reply.contextList.some((link) => link.set === name));
  return h.div.class(cn("flex flex-col gap-1.5")).children(
    ...reply.contextList.map((link, which) =>
      h.div
        .class(cn("flex items-center gap-1 rounded-md border border-border bg-black/15 pl-2"))
        .key(link.set)
        .children(
          h.span.class(cn("min-w-0 flex-1 truncate text-sm")).children(link.set),
          Check(h, "Chained", link.isChained, (chained) =>
            QuickRepliesMessage.ToggledContextChained({ at, which, chained }),
          ),
          h.button
            .class(cn(iconButton, "hover:text-destructive"))
            .attrs({ type: "button", "aria-label": `Unlink ${link.set}` })
            .on("click", QuickRepliesMessage.RemovedContextLink({ at, which }))
            .children(Icon(h, X, "size-4")),
        ),
    ),
    spare.length > 0 &&
      h.select
        .class(cn(input))
        .attr("aria-label", "Link a set into this menu")
        .value("")
        .on("change", ({ value }) =>
          value === "" ? undefined : QuickRepliesMessage.AddedContextLink({ at, set: value }),
        )
        .children(
          h.option.attr("value", "").children("Link a set…"),
          ...spare.map((name) => h.option.attr("value", name).children(name)),
        ),
  );
};

const ReplyFields = (h: H, reply: Reply, at: number, names: ReadonlyArray<string>) =>
  h.div.class(cn("flex flex-col gap-3 border-t border-border p-3")).children(
    h.div
      .class(cn("grid gap-3 sm:grid-cols-2"))
      .children(
        Field(h, "Label", [text(h, at, "label", reply.label)]),
        Field(h, "Tooltip", [text(h, at, "title", reply.title)]),
        Field(h, "Font Awesome icon", [text(h, at, "icon", reply.icon ?? "")]),
        Field(h, "Automation id", [text(h, at, "automationId", reply.automationId)]),
      ),
    Field(h, "Script", [
      h.textarea
        .class(cn(input, "h-auto min-h-28 py-2 font-mono text-xs leading-5"))
        .attrs({ placeholder: "/echo Hello", rows: "6", spellcheck: "false" })
        .value(reply.message)
        .on("input", ({ value }) =>
          QuickRepliesMessage.UpdatedReplyText({ at, field: "message", text: value }),
        ),
    ]),
    h.div.class(cn("grid gap-x-4 sm:grid-cols-2")).children(
      Check(h, "Show the label beside the icon", reply.showLabel, (on) =>
        QuickRepliesMessage.ToggledReplyFlag({ at, field: "showLabel", on }),
      ),
      Check(h, "Keep the button off the bar", reply.isHidden, (on) =>
        QuickRepliesMessage.ToggledReplyFlag({ at, field: "isHidden", on }),
      ),
      Check(h, "Stop triggers while this runs", reply.preventAutoExecute, (on) =>
        QuickRepliesMessage.ToggledReplyFlag({ at, field: "preventAutoExecute", on }),
      ),
    ),
    h.fieldset
      .class(cn("flex flex-col gap-1 rounded-md border border-border p-3"))
      .children(
        h.legend.class(cn("px-1 text-xs text-muted-foreground")).children("Runs by itself"),
        h.div
          .class(cn("grid gap-x-4 sm:grid-cols-2"))
          .children(
            ...triggers.map(([field, label]) =>
              Check(h, label, reply[field], (on) =>
                QuickRepliesMessage.ToggledReplyFlag({ at, field, on }),
              ),
            ),
          ),
      ),
    Field(h, "Context menu", [ContextLinks(h, reply, at, names)]),
  );

const ReplyRow = (
  h: H,
  reply: Reply,
  at: number,
  set: QuickReplySet,
  open: boolean,
  names: ReadonlyArray<string>,
) =>
  h.li.class(cn("overflow-hidden rounded-lg border border-border bg-black/15")).children(
    h.div.class(cn("flex items-center gap-1 py-1 pr-1 pl-2")).children(
      h.button
        .class(cn("flex min-w-0 flex-1 items-center gap-2 py-1 text-left text-sm"))
        .attrs({ type: "button", "aria-expanded": open ? "true" : "false" })
        .on("click", QuickRepliesMessage.ToggledReplyOpen({ at }))
        .children(
          Icon(h, open ? ChevronUp : ChevronDown, "size-4 shrink-0 text-muted-foreground"),
          h.span
            .class(cn("truncate", reply.isHidden && "text-muted-foreground line-through"))
            .children(reply.label || "Untitled"),
          runsItself(reply) &&
            h.span
              .class(cn("shrink-0 text-primary"))
              .attr("title", "Runs by itself")
              .children(Icon(h, Zap, "size-3.5")),
        ),
      h.button
        .class(iconButton)
        .attrs({ type: "button", "aria-label": "Move up" })
        .disabled(at === 0)
        .on("click", QuickRepliesMessage.MovedReply({ at, by: -1 }))
        .children(Icon(h, ChevronUp, "size-4")),
      h.button
        .class(iconButton)
        .attrs({ type: "button", "aria-label": "Move down" })
        .disabled(at === set.replies.length - 1)
        .on("click", QuickRepliesMessage.MovedReply({ at, by: 1 }))
        .children(Icon(h, ChevronDown, "size-4")),
      h.button
        .class(cn(iconButton, "hover:text-destructive"))
        .attrs({ type: "button", "aria-label": "Delete reply" })
        .on("click", QuickRepliesMessage.RemovedReply({ at }))
        .children(Icon(h, Trash2, "size-4")),
    ),
    open && ReplyFields(h, reply, at, names),
  );

const Name = (h: H, set: QuickReplySet, renaming: string | null) =>
  renaming === null
    ? h.div.class(cn("flex min-w-0 items-center gap-2")).children(
        h.h3.class(cn("min-w-0 truncate font-serif text-lg")).children(set.name),
        h.button
          .class(iconButton)
          .attrs({ type: "button", "aria-label": "Rename set" })
          .on("click", QuickRepliesMessage.ClickedRenameSet())
          .children(Icon(h, Pencil, "size-3.5")),
      )
    : h.form
        .class(cn("flex min-w-0 flex-1 items-center gap-2"))
        .on("submit", QuickRepliesMessage.SubmittedRenameSet())
        .children(
          h.input
            .class(cn(input, "flex-1"))
            .attr("aria-label", "Set name")
            .value(renaming)
            .on("input", ({ value }) => QuickRepliesMessage.UpdatedRenameSet({ text: value })),
          h.button.class(cn(quietButton)).attr("type", "submit").children("Rename"),
          h.button
            .class(cn(quietButton))
            .attr("type", "button")
            .on("click", QuickRepliesMessage.CancelledRenameSet())
            .children("Cancel"),
        );

/** One set open for editing: its own switches, then a row per reply. */
export const SetEditor = (
  h: H,
  options: {
    readonly set: QuickReplySet;
    readonly names: ReadonlyArray<string>;
    readonly open: number | null;
    readonly renaming: string | null;
    readonly dirty: boolean;
    readonly confirmingDelete: boolean;
  },
) => {
  const { set } = options;
  return h.section
    .class(cn("flex flex-col gap-4 rounded-lg border border-primary/30 bg-black/20 p-3 sm:p-4"))
    .children(
      h.header.class(cn("flex flex-wrap items-center gap-2")).children(
        Name(h, set, options.renaming),
        h.span.class(cn("flex-1")),
        h.button
          .class(cn(quietButton, "hover:text-destructive"))
          .attr("type", "button")
          .on("click", QuickRepliesMessage.ClickedDeleteSet())
          .children(
            Icon(h, Trash2, "size-4"),
            options.confirmingDelete ? "Click again to delete this set" : "Delete set",
          ),
        h.button
          .class(cn(quietButton))
          .attr("type", "button")
          .on("click", QuickRepliesMessage.ClosedSet())
          .children("Close"),
        h.button
          .class(saveButton)
          .attr("type", "button")
          .disabled(!options.dirty)
          .on("click", QuickRepliesMessage.SubmittedSet())
          .children("Save set"),
      ),
      h.div
        .class(cn("grid gap-x-4 gap-y-1 sm:grid-cols-2"))
        .children(
          ...setFlags.map(([field, label]) =>
            Check(h, label, set[field], (on) => QuickRepliesMessage.ToggledSetFlag({ field, on })),
          ),
        ),
      Field(h, "Button colour", [
        h.div.class(cn("flex items-center gap-2")).children(
          h.input
            .class(cn("size-9 shrink-0 rounded-md border border-border bg-input"))
            .attrs({ type: "color", "aria-label": "Pick a colour" })
            .value(set.color === TRANSPARENT ? "#7fb0e6" : set.color)
            .on("input", ({ value }) => QuickRepliesMessage.UpdatedColor({ text: value })),
          h.input
            .class(cn(input, "flex-1 font-mono text-xs"))
            .attrs({ "aria-label": "Colour", placeholder: TRANSPARENT })
            .value(set.color)
            .on("input", ({ value }) => QuickRepliesMessage.UpdatedColor({ text: value })),
        ),
      ]),
      set.replies.length === 0
        ? h.p.class(cn("text-sm text-muted-foreground")).children("No replies in this set yet.")
        : h.ul
            .class(cn("flex flex-col gap-1.5"))
            .children(
              ...set.replies.map((reply, at) =>
                ReplyRow(h, reply, at, set, options.open === at, options.names).key(
                  String(reply.id ?? at),
                ),
              ),
            ),
      h.button
        .class(cn(quietButton, "self-start"))
        .attr("type", "button")
        .on("click", QuickRepliesMessage.ClickedAddReply())
        .children(Icon(h, Plus, "size-4"), "Add reply"),
    );
};
