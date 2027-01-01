import type { Html } from "@effect/ui/html";
import { ChevronLeft, Download, Pencil, Plus, Trash2, WandSparkles } from "lucide";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { input, Note, quietButton, saveButton } from "../../../components/ui/Panel.ts";
import { AppRoute, assistantUrl } from "../../../routes.ts";
import { WorldsMessage } from "../actions.ts";
import { EntryView } from "./EntryView.ts";
import { entriesOf, matchesFilter, type World } from "./entries.ts";

type H = Html.H<WorldsMessage>;

const noRawKeys: Readonly<Record<string, string>> = {};

export interface EditorState {
  readonly open: string | null;
  readonly rawKeys: Readonly<Record<string, string>>;
  readonly filter: string;
  readonly renaming: string | null;
  readonly confirmingDelete: boolean;
  readonly dirty: boolean;
  readonly status: string;
  readonly error: string;
}

const WorldActions = (h: H, name: string, state: EditorState, compact: boolean) => [
  state.renaming === null &&
    h.button
      .class(cn(quietButton, compact ? "h-9 px-2.5 text-xs" : "px-2"))
      .attrs({ type: "button", title: "Rename lorebook", "aria-label": "Rename lorebook" })
      .on("click", WorldsMessage.ClickedStartRename())
      .children(Icon(h, Pencil, "size-3.5"), compact && "Rename"),
  h.a
    .class(cn(quietButton, compact ? "h-9 px-2.5 text-xs" : "px-2"))
    .attrs({
      href: `/api/worlds/${encodeURIComponent(name)}`,
      download: `${name}.json`,
      title: "Export JSON",
      "aria-label": "Export lorebook JSON",
    })
    .children(Icon(h, Download, "size-3.5"), compact && "Export"),
  h.a
    .class(cn(quietButton, compact ? "h-9 px-2.5 text-xs" : ""))
    .attr("href", assistantUrl(undefined, { world: name }))
    .children(Icon(h, WandSparkles, "size-3.5 text-primary"), "Assistant"),
  h.button
    .class(
      cn(
        quietButton,
        compact
          ? "ml-auto h-9 min-w-9 px-2.5 text-xs hover:text-destructive"
          : "px-2 hover:text-destructive",
        state.confirmingDelete && "bg-destructive/15 text-destructive",
      ),
    )
    .attrs({
      type: "button",
      title: state.confirmingDelete ? "Click again to delete" : "Delete lorebook",
      "aria-label": "Delete lorebook",
    })
    .on("click", WorldsMessage.ClickedDeleteWorld())
    .children(
      Icon(h, Trash2, "size-3.5"),
      state.confirmingDelete && h.span.class(cn("text-xs")).children("Confirm"),
    ),
];

/** The open lorebook's header, filter box, entry list and actions. */
export const WorldEditor = (h: H, name: string, world: World, state: EditorState) => {
  const allEntries = entriesOf(world);
  const needle = state.filter.trim().toLowerCase();
  const entries = allEntries.filter(([, entry]) => matchesFilter(entry, needle));
  return h.div.class(cn("flex min-w-0 flex-1 flex-col")).children(
    h.header
      .class(
        cn("flex h-14 shrink-0 items-center gap-2 border-b border-border px-3 sm:gap-3 sm:px-5"),
      )
      .children(
        h.a
          .class(cn(quietButton, "size-9 justify-center px-0 md:hidden"))
          .attrs({
            href: AppRoute.print(AppRoute.Worlds({ search: {} })),
            "aria-label": "All lorebooks",
          })
          .children(Icon(h, ChevronLeft, "size-5")),
        state.renaming !== null
          ? h.form
              .class(cn("flex min-w-0 flex-1 items-center gap-1.5 sm:flex-none"))
              .on("submit", WorldsMessage.SubmittedRename())
              .children(
                h.input
                  .class(cn(input, "min-w-0 flex-1 sm:h-8 sm:w-44"))
                  .attr("aria-label", "Rename lorebook")
                  .value(state.renaming)
                  .on("input", ({ value }) => WorldsMessage.UpdatedRenameText({ text: value })),
                h.button
                  .class(cn(saveButton, "h-9 px-3 text-xs sm:h-8"))
                  .attr("type", "submit")
                  .children("Save"),
                h.button
                  .class(cn(quietButton, "h-9 px-2.5 text-xs sm:h-8"))
                  .attr("type", "button")
                  .on("click", WorldsMessage.CancelledRename())
                  .children("Cancel"),
              )
          : h.div
              .class(cn("flex min-w-0 flex-1 items-baseline gap-2"))
              .children(
                h.h2.class(cn("min-w-0 truncate font-serif text-lg")).children(name),
                h.span
                  .class(cn("shrink-0 text-xs text-muted-foreground tabular-nums sm:text-sm"))
                  .children(
                    `${allEntries.length} ${allEntries.length === 1 ? "entry" : "entries"}`,
                  ),
              ),
        state.renaming === null &&
          h.div
            .class(cn("hidden items-center gap-1 sm:flex"))
            .children(...WorldActions(h, name, state, false)),
        state.renaming === null &&
          state.dirty &&
          h.button
            .class(cn(quietButton, "px-2.5 sm:px-3"))
            .attr("type", "button")
            .on("click", WorldsMessage.ClickedDiscard())
            .children("Discard"),
        state.renaming === null &&
          h.button
            .class(cn(saveButton, "px-3 sm:px-4"))
            .attr("type", "button")
            .disabled(!state.dirty)
            .on("click", WorldsMessage.ClickedSave())
            .children(
              h.span.class(cn("sm:hidden")).children("Save"),
              h.span.class(cn("hidden sm:inline")).children("Save lorebook"),
            ),
      ),
    state.renaming === null &&
      h.div
        .class(
          cn(
            "flex shrink-0 items-center gap-1 border-b border-border bg-black/10 px-2 py-1 sm:hidden",
          ),
        )
        .children(...WorldActions(h, name, state, true)),
    h.div.class(cn("flex-1 overflow-y-auto")).children(
      h.div.class(cn("mx-auto flex max-w-4xl flex-col gap-2 p-3 sm:px-6 sm:py-5")).children(
        Note(h, state.error, "error"),
        Note(h, state.status),
        allEntries.length > 0 &&
          h.input
            .class(cn(input, "mb-1 sm:h-8"))
            .attrs({
              type: "search",
              enterkeyhint: "search",
              placeholder: "Filter entries by title, key, or content…",
              "aria-label": "Filter entries",
            })
            .value(state.filter)
            .on("input", ({ value }) => WorldsMessage.UpdatedFilter({ text: value })),
        ...entries.map(([uid, entry]) =>
          h.lazy(
            EntryView,
            uid,
            entry,
            uid === state.open,
            uid === state.open ? state.rawKeys : noRawKeys,
          ),
        ),
        entries.length === 0 &&
          needle !== "" &&
          h.p
            .class(cn("py-4 text-center text-sm text-muted-foreground"))
            .children("No entries match that filter."),
        h.button
          .class(cn(quietButton, "self-start"))
          .attr("type", "button")
          .on("click", WorldsMessage.ClickedAddEntry())
          .children(Icon(h, Plus, "size-4"), "Add entry"),
      ),
    ),
  );
};
