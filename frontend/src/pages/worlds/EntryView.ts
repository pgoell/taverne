import type { Html } from "@effect/ui/html";
import type { Schema } from "effect";
import { ChevronDown, Pin, Trash2 } from "lucide";
import { cn } from "../../components/ui/cn.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { input, quietButton } from "../../components/ui/Panel.ts";
import { WorldsMessage } from "./actions.ts";
import { type Entry, keys, logics, number, positions, text } from "./entries.ts";

type H = Html.H<WorldsMessage>;

const set = (uid: string, key: string) => (value: Schema.Json) =>
  WorldsMessage.UpdatedEntry({ uid, key, value });

const splitKeys = (value: string) =>
  value
    .split(",")
    .map((key) => key.trim())
    .filter((key) => key !== "");

const Labelled = (h: H, label: string, className?: string) =>
  h.label
    .class(cn("flex flex-col gap-1.5", className))
    .children(h.span.class(cn("text-xs font-medium text-muted-foreground")).children(label));

const TextInput = (h: H, uid: string, key: string, value: string, placeholder = "") =>
  h.input
    .class(input)
    .attr("placeholder", placeholder)
    .value(value)
    .on("input", ({ value }) => set(uid, key)(value));

const KeysInput = (
  h: H,
  uid: string,
  key: string,
  value: ReadonlyArray<string>,
  placeholder: string,
) =>
  h.input
    .class(input)
    .attr("placeholder", placeholder)
    .value(value.join(", "))
    .on("change", ({ value }) => set(uid, key)(splitKeys(value)));

const NumberInput = (h: H, uid: string, key: string, value: number | null) =>
  h.input
    .class(cn(input, "tabular-nums"))
    .attrs({ type: "number", placeholder: "default" })
    .value(value === null ? "" : String(value))
    .on("input", ({ value }) => set(uid, key)(value === "" ? null : Number(value)));

const Toggle = (h: H, uid: string, key: string, label: string, on: boolean) =>
  h.label.class(cn("inline-flex cursor-pointer items-center gap-2 text-sm")).children(
    h.input
      .class(cn("size-4 accent-(--primary)"))
      .attr("type", "checkbox")
      .checked(on)
      .on("change", ({ checked }) => set(uid, key)(checked)),
    label,
  );

const optional = (entry: Entry, key: string) => {
  const value = entry[key];
  return typeof value === "number" ? value : null;
};

const Select = (
  h: H,
  uid: string,
  key: string,
  value: number,
  options: ReadonlyArray<{ readonly value: number; readonly label: string }>,
) =>
  h.select
    .class(cn(input, "px-2"))
    .value(String(value))
    .on("change", ({ value }) => set(uid, key)(Number(value)))
    .children(
      ...options.map((option) =>
        h.option.attr("value", String(option.value)).children(option.label),
      ),
    );

const Advanced = (h: H, uid: string, entry: Entry) =>
  h.details
    .class(cn("rounded-md border border-border"))
    .children(
      h.summary
        .class(cn("cursor-pointer list-none px-3 py-2 text-sm text-muted-foreground select-none"))
        .children("Advanced"),
      h.div
        .class(cn("grid gap-3 px-3 pb-3 sm:grid-cols-3"))
        .children(
          Labelled(h, "Secondary keys", "sm:col-span-2").children(
            KeysInput(h, uid, "keysecondary", keys(entry, "keysecondary"), ""),
          ),
          Labelled(h, "Secondary logic").children(
            Select(h, uid, "selectiveLogic", number(entry, "selectiveLogic", 0), logics),
          ),
          Labelled(h, "Scan depth").children(
            NumberInput(h, uid, "scanDepth", optional(entry, "scanDepth")),
          ),
          Labelled(h, "Probability %").children(
            NumberInput(h, uid, "probability", optional(entry, "probability")),
          ),
          Labelled(h, "Inclusion group").children(TextInput(h, uid, "group", text(entry, "group"))),
          Labelled(h, "Sticky").children(NumberInput(h, uid, "sticky", optional(entry, "sticky"))),
          Labelled(h, "Cooldown").children(
            NumberInput(h, uid, "cooldown", optional(entry, "cooldown")),
          ),
          Labelled(h, "Delay").children(NumberInput(h, uid, "delay", optional(entry, "delay"))),
          h.div
            .class(cn("flex flex-wrap gap-x-5 gap-y-2 sm:col-span-3"))
            .children(
              Toggle(h, uid, "caseSensitive", "Case sensitive", entry.caseSensitive === true),
              Toggle(h, uid, "matchWholeWords", "Whole words", entry.matchWholeWords === true),
              Toggle(
                h,
                uid,
                "excludeRecursion",
                "Not triggered by other entries",
                entry.excludeRecursion === true,
              ),
              Toggle(
                h,
                uid,
                "preventRecursion",
                "Triggers no other entries",
                entry.preventRecursion === true,
              ),
            ),
        ),
    );

const Editor = (h: H, uid: string, entry: Entry) => {
  const position = number(entry, "position", 0);
  return h.div.class(cn("flex flex-col gap-3 border-t border-border p-4")).children(
    h.div
      .class(cn("grid gap-3 sm:grid-cols-2"))
      .children(
        Labelled(h, "Title").children(
          TextInput(h, uid, "comment", text(entry, "comment"), "What this entry is about"),
        ),
        Labelled(h, "Keys").children(
          KeysInput(h, uid, "key", keys(entry, "key"), "dragon, wyrm, Eldoria"),
        ),
      ),
    h.label.class(cn("flex flex-col gap-1.5")).children(
      h.span.class(cn("text-xs font-medium text-muted-foreground")).children("Content"),
      h.textarea
        .class(cn(input, "h-auto py-2 leading-6"))
        .attr("rows", "6")
        .value(text(entry, "content"))
        .on("input", ({ value }) => set(uid, "content")(value)),
    ),
    h.div
      .class(cn("grid gap-3 sm:grid-cols-4"))
      .children(
        Labelled(h, "Position", "sm:col-span-2").children(
          Select(h, uid, "position", position, positions),
        ),
        position === 4 &&
          Labelled(h, "Depth").children(NumberInput(h, uid, "depth", optional(entry, "depth"))),
        Labelled(h, "Order").children(NumberInput(h, uid, "order", optional(entry, "order"))),
      ),
    h.div.class(cn("flex flex-wrap items-center gap-x-5 gap-y-2")).children(
      Toggle(h, uid, "constant", "Always on", entry.constant === true),
      h.span.class(cn("flex-1")),
      h.button
        .class(cn(quietButton, "hover:text-destructive"))
        .attr("type", "button")
        .on("click", WorldsMessage.ClickedDeleteEntry({ uid }))
        .children(Icon(h, Trash2, "size-4"), "Delete entry"),
    ),
    Advanced(h, uid, entry),
  );
};

/** One lorebook entry: a row with its title and keys, opening into its fields. */
export const EntryView = (h: H, uid: string, entry: Entry, open: boolean) => {
  const enabled = entry.disable !== true;
  const words = keys(entry, "key");
  return h.article
    .class(
      cn("overflow-hidden rounded-lg border border-border bg-black/15", !enabled && "opacity-60"),
    )
    .children(
      h.div.class(cn("flex items-center gap-3 px-3 py-2.5")).children(
        h.input
          .class(cn("size-4 accent-(--primary)"))
          .attrs({ type: "checkbox", "aria-label": "Enabled", title: "Enabled" })
          .checked(enabled)
          .on("change", ({ checked }) => set(uid, "disable")(!checked)),
        h.button
          .class(cn("flex min-w-0 flex-1 items-center gap-3 text-left"))
          .attrs({ type: "button", "aria-expanded": open ? "true" : "false" })
          .on("click", WorldsMessage.ClickedEntry({ uid }))
          .children(
            entry.constant === true && Icon(h, Pin, "size-3.5 shrink-0 text-primary"),
            h.span
              .class(cn("truncate text-sm font-medium"))
              .children(text(entry, "comment") || "Untitled entry"),
            h.span
              .class(cn("truncate text-xs text-muted-foreground"))
              .children(words.length === 0 ? "no keys" : words.join(" · ")),
            h.span
              .class(cn("ml-auto"))
              .children(
                Icon(
                  h,
                  ChevronDown,
                  cn("size-4 text-muted-foreground transition-transform", open && "rotate-180"),
                ),
              ),
          ),
      ),
      open && Editor(h, uid, entry),
    );
};
