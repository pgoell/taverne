import type { Html } from "@effect/ui/html";
import type { Schema } from "effect";
import { ChevronDown, Pin, Trash2 } from "lucide";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { input, quietButton } from "../../../components/ui/Panel.ts";
import { WorldsMessage } from "../actions.ts";
import { type Entry, keys, logics, number, positions, roles, text } from "./entries.ts";

type H = Html.H<WorldsMessage>;

const set = (uid: string, key: string) => (value: Schema.Json) =>
  WorldsMessage.UpdatedEntry({ uid, key, value });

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
  raw: string | undefined,
  placeholder: string,
) =>
  h.input
    .class(input)
    .attr("placeholder", placeholder)
    .value(raw ?? value.join(", "))
    .on("input", ({ value }) => WorldsMessage.UpdatedKeys({ uid, key, text: value }));

const NumberInput = (h: H, uid: string, key: string, value: number | null) =>
  h.input
    .class(cn(input, "tabular-nums"))
    .attrs({ type: "number", inputmode: "numeric", placeholder: "default" })
    .value(value === null ? "" : String(value))
    .on("input", ({ value }) => {
      if (value === "") return set(uid, key)(null);
      const parsed = Number(value);
      return Number.isFinite(parsed) ? set(uid, key)(parsed) : undefined;
    });

const Toggle = (h: H, uid: string, key: string, label: string, on: boolean) =>
  h.label
    .class(cn("inline-flex min-h-9 cursor-pointer items-center gap-2 text-sm sm:min-h-0"))
    .children(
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

const TriState = (h: H, uid: string, key: string, value: Schema.Json | undefined) => {
  const current = value === true ? "true" : value === false ? "false" : "null";
  return h.select
    .class(cn(input, "px-2"))
    .value(current)
    .on("change", ({ value }) =>
      set(uid, key)(value === "true" ? true : value === "false" ? false : null),
    )
    .children(
      h.option.attr("value", "null").children("Inherit global"),
      h.option.attr("value", "true").children("On"),
      h.option.attr("value", "false").children("Off"),
    );
};

const scanSources: ReadonlyArray<readonly [string, string]> = [
  ["matchPersonaDescription", "Persona description"],
  ["matchCharacterDescription", "Character description"],
  ["matchCharacterPersonality", "Character personality"],
  ["matchCharacterDepthPrompt", "Character depth prompt"],
  ["matchScenario", "Scenario"],
  ["matchCreatorNotes", "Creator notes"],
];

const delayLevel = (entry: Entry): number | null => {
  if (entry.delayUntilRecursion === true) return 1;
  if (typeof entry.delayUntilRecursion === "number") return entry.delayUntilRecursion;
  return null;
};

const Advanced = (h: H, uid: string, entry: Entry, rawKeys: Readonly<Record<string, string>>) =>
  h.details
    .class(cn("group/adv rounded-md border border-border"))
    .children(
      h.summary
        .class(
          cn(
            "flex min-h-10 cursor-pointer list-none items-center justify-between px-3 py-2 text-sm text-muted-foreground select-none [&::-webkit-details-marker]:hidden",
          ),
        )
        .children(
          "Advanced",
          Icon(h, ChevronDown, "size-4 transition-transform group-open/adv:rotate-180"),
        ),
      h.div
        .class(cn("grid gap-3 px-3 pb-3 sm:grid-cols-3"))
        .children(
          Labelled(h, "Secondary keys", "sm:col-span-2").children(
            KeysInput(
              h,
              uid,
              "keysecondary",
              keys(entry, "keysecondary"),
              rawKeys.keysecondary,
              "",
            ),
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
          Labelled(h, "Delay until recursion").children(
            NumberInput(h, uid, "delayUntilRecursion", delayLevel(entry)),
          ),
          Labelled(h, "Inclusion group").children(TextInput(h, uid, "group", text(entry, "group"))),
          Labelled(h, "Group weight").children(
            NumberInput(h, uid, "groupWeight", optional(entry, "groupWeight")),
          ),
          Labelled(h, "Automation ID").children(
            TextInput(h, uid, "automationId", text(entry, "automationId"), "Quick reply ID"),
          ),
          Labelled(h, "Sticky").children(NumberInput(h, uid, "sticky", optional(entry, "sticky"))),
          Labelled(h, "Cooldown").children(
            NumberInput(h, uid, "cooldown", optional(entry, "cooldown")),
          ),
          Labelled(h, "Delay").children(NumberInput(h, uid, "delay", optional(entry, "delay"))),
          Labelled(h, "Case sensitive").children(
            TriState(h, uid, "caseSensitive", entry.caseSensitive),
          ),
          Labelled(h, "Whole words").children(
            TriState(h, uid, "matchWholeWords", entry.matchWholeWords),
          ),
          Labelled(h, "Group scoring").children(
            TriState(h, uid, "useGroupScoring", entry.useGroupScoring),
          ),
          Labelled(h, "Generation triggers", "sm:col-span-3").children(
            KeysInput(
              h,
              uid,
              "triggers",
              keys(entry, "triggers"),
              rawKeys.triggers,
              "normal, continue, impersonate, swipe, regenerate, quiet",
            ),
          ),
          h.div
            .class(cn("flex flex-wrap gap-x-5 gap-y-2 sm:col-span-3"))
            .children(
              Toggle(h, uid, "selective", "Use secondary keys", entry.selective !== false),
              Toggle(h, uid, "useProbability", "Use probability", entry.useProbability !== false),
              Toggle(
                h,
                uid,
                "vectorized",
                "Vectorized (semantic recall)",
                entry.vectorized === true,
              ),
              Toggle(h, uid, "ignoreBudget", "Ignore token budget", entry.ignoreBudget === true),
              Toggle(h, uid, "groupOverride", "Prioritize in group", entry.groupOverride === true),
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
          h.div
            .class(cn("flex flex-col gap-1.5 border-t border-border pt-2 sm:col-span-3"))
            .children(
              h.span
                .class(cn("text-xs font-medium text-muted-foreground"))
                .children("Additional scan sources"),
              h.div
                .class(cn("flex flex-wrap gap-x-5 gap-y-2"))
                .children(
                  ...scanSources.map(([field, label]) =>
                    Toggle(h, uid, field, label, entry[field] === true),
                  ),
                ),
            ),
        ),
    );

const Editor = (h: H, uid: string, entry: Entry, rawKeys: Readonly<Record<string, string>>) => {
  const position = number(entry, "position", 0);
  return h.div.class(cn("flex flex-col gap-3 border-t border-border p-4")).children(
    h.div
      .class(cn("grid gap-3 sm:grid-cols-2"))
      .children(
        Labelled(h, "Title").children(
          TextInput(h, uid, "comment", text(entry, "comment"), "What this entry is about"),
        ),
        Labelled(h, "Keys").children(
          KeysInput(h, uid, "key", keys(entry, "key"), rawKeys.key, "dragon, wyrm, Eldoria"),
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
        position === 4 &&
          Labelled(h, "Role").children(Select(h, uid, "role", number(entry, "role", 0), roles)),
        position === 7 &&
          Labelled(h, "Outlet name").children(
            TextInput(h, uid, "outletName", text(entry, "outletName"), "outlet_name"),
          ),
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
    Advanced(h, uid, entry, rawKeys),
  );
};

/** One lorebook entry: a row with its title and keys, opening into its fields. */
export const EntryView = (
  h: H,
  uid: string,
  entry: Entry,
  open: boolean,
  rawKeys: Readonly<Record<string, string>>,
) => {
  const enabled = entry.disable !== true;
  const words = keys(entry, "key");
  return h.article
    .class(
      cn(
        "overflow-hidden rounded-lg border border-border bg-black/15",
        !enabled && "opacity-60",
        !open && "entry-cv",
      ),
    )
    .children(
      h.div.class(cn("flex items-center gap-2.5 px-3 py-2.5 sm:gap-3")).children(
        h.label
          .class(
            cn(
              "-m-2 flex size-9 shrink-0 cursor-pointer items-center justify-center sm:m-0 sm:size-auto",
            ),
          )
          .children(
            h.input
              .class(cn("size-4 accent-(--primary)"))
              .attrs({ type: "checkbox", "aria-label": "Enabled", title: "Enabled" })
              .checked(enabled)
              .on("change", ({ checked }) => set(uid, "disable")(!checked)),
          ),
        h.button
          .class(cn("flex min-w-0 flex-1 items-center gap-2 text-left sm:gap-3"))
          .attrs({ type: "button", "aria-expanded": open ? "true" : "false" })
          .on("click", WorldsMessage.ClickedEntry({ uid }))
          .children(
            h.span
              .class(
                cn("flex min-w-0 flex-1 flex-col gap-0.5 sm:flex-row sm:items-center sm:gap-3"),
              )
              .children(
                h.span
                  .class(cn("flex min-w-0 items-center gap-1.5"))
                  .children(
                    entry.constant === true && Icon(h, Pin, "size-3.5 shrink-0 text-primary"),
                    h.span
                      .class(cn("truncate text-sm font-medium"))
                      .children(text(entry, "comment") || "Untitled entry"),
                  ),
                h.span
                  .class(cn("truncate text-xs text-muted-foreground"))
                  .children(words.length === 0 ? "no keys" : words.join(", ")),
              ),
            h.span
              .class(cn("ml-auto shrink-0"))
              .children(
                Icon(
                  h,
                  ChevronDown,
                  cn("size-4 text-muted-foreground transition-transform", open && "rotate-180"),
                ),
              ),
          ),
      ),
      open && Editor(h, uid, entry, rawKeys),
    );
};
