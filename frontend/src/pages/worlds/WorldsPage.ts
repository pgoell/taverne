import { Command, Component, Head, Router } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import {
  BookOpen,
  ChevronLeft,
  Download,
  FileUp,
  Globe,
  Pencil,
  Plus,
  SlidersHorizontal,
  Trash2,
  WandSparkles,
} from "lucide";
import { Taverne } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { pageSurface } from "../../components/ui/glass.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { input, Note, quietButton, saveButton } from "../../components/ui/Panel.ts";
import { Unsaved } from "../../components/unsaved/Unsaved.ts";
import { ListWorlds } from "../../queries/worlds/ListWorlds.ts";
import { ReadWorld } from "../../queries/worlds/ReadWorld.ts";
import { AppRoute, assistantUrl } from "../../routes.ts";
import {
  DeleteWorld,
  ImportWorld,
  PickGlobalWorlds,
  RenameWorld,
  SaveWorld,
  WorldsMessage,
} from "./actions.ts";
import { EntryView } from "./EntryView.ts";
import {
  type Entry,
  entriesOf,
  keys,
  nameTaken,
  storedName,
  text,
  validWorldName,
  type World,
  withField,
  withNewEntry,
  withoutEntry,
} from "./entries.ts";

const noRawKeys: Readonly<Record<string, string>> = {};

const splitKeys = (value: string) =>
  value
    .split(",")
    .map((key) => key.trim())
    .filter((key) => key !== "");

const WorldsModel = Schema.Struct({
  draft: Schema.NullOr(Schema.Record(Schema.String, Schema.Json)),
  open: Schema.NullOr(Schema.String),
  rawKeys: Schema.Record(Schema.String, Schema.String),
  filter: Schema.String,
  renaming: Schema.NullOr(Schema.String),
  confirmingDelete: Schema.Boolean,
  newName: Schema.String,
  nameError: Schema.String,
  status: Schema.String,
  error: Schema.String,
});
type WorldsModel = typeof WorldsModel.Type;

const WorldsDef = Html.component({
  name: "WorldsPage",
  props: Schema.Struct({ name: Schema.NullOr(Schema.String) }),
  model: WorldsModel,
  message: WorldsMessage,
  queries: {
    worlds: { query: ListWorlds, args: () => ({}) },
    world: {
      query: ReadWorld,
      args: ({ props }) => (props.name === null ? undefined : { name: props.name }),
    },
  },
});

type H = Html.H<WorldsMessage>;

const worldUrl = (name: string) => AppRoute.print(AppRoute.Worlds({ search: { name } }));

const List = (
  h: H,
  names: ReadonlyArray<string>,
  global: ReadonlyArray<string>,
  current: string | null,
  newName: string,
  nameError: string,
) =>
  h.aside
    .class(
      cn(
        "flex w-full shrink-0 flex-col gap-1 overflow-y-auto p-3 md:w-64 md:border-r md:border-border",
        current !== null && "max-md:hidden",
      ),
    )
    .children(
      h.div.class(cn("mb-2 flex items-center justify-between px-1 md:hidden")).children(
        h.h1.class(cn("font-serif text-xl")).children("Lorebooks"),
        h.a
          .class(cn(quietButton, "h-9 px-2.5 text-xs"))
          .attrs({
            href: AppRoute.print(AppRoute.Settings({ search: { section: "worlds" } })),
            title: "Global lorebook settings",
          })
          .children(Icon(h, SlidersHorizontal, "size-3.5"), "Settings"),
      ),
      h.form
        .class(cn("mb-2 flex gap-1.5"))
        .on("submit", WorldsMessage.SubmittedNewWorld())
        .children(
          h.input
            .class(cn(input, "md:h-8"))
            .attrs({ placeholder: "New lorebook", "aria-label": "New lorebook name" })
            .value(newName)
            .on("input", ({ value }) => WorldsMessage.UpdatedNewName({ text: value })),
          h.button
            .class(cn(quietButton, "px-2.5 md:h-8 md:px-2"))
            .attrs({ type: "submit", "aria-label": "Create lorebook" })
            .disabled(newName.trim() === "")
            .children(Icon(h, Plus, "size-4")),
        ),
      nameError !== "" &&
        h.p
          .class(cn("-mt-1 mb-2 px-1 text-xs text-destructive"))
          .attr("role", "alert")
          .children(nameError),
      h.div.class(cn("mb-2 flex items-center gap-1.5")).children(
        h.label
          .class(
            cn(
              quietButton,
              "flex-1 cursor-pointer justify-center border border-border bg-black/15 text-xs md:h-8 md:border-0 md:bg-transparent",
            ),
          )
          .children(
            Icon(h, FileUp, "size-3.5"),
            "Import JSON",
            h.input
              .class(cn("sr-only"))
              .attrs({ type: "file", accept: ".json,application/json" })
              .value("")
              .on("change", ({ files }) => WorldsMessage.ChoseImport({ files })),
          ),
        h.a
          .class(cn(quietButton, "hidden px-2 text-xs sm:h-8 md:inline-flex"))
          .attrs({
            href: AppRoute.print(AppRoute.Settings({ search: { section: "worlds" } })),
            title: "Global lorebook settings",
            "aria-label": "Global lorebook settings",
          })
          .children(Icon(h, SlidersHorizontal, "size-3.5")),
      ),
      names.length === 0 &&
        h.p.class(cn("px-2 text-sm text-muted-foreground")).children("No lorebooks yet."),
      ...names.map((name) => {
        const isGlobal = global.includes(name);
        return h.div
          .class(
            cn(
              "group flex items-center gap-1 rounded-md pr-1 transition-colors hover:bg-accent",
              name === current && "bg-accent",
            ),
          )
          .children(
            h.a
              .class(cn("flex min-w-0 flex-1 items-center gap-2 px-2 py-2.5 text-sm md:py-1.5"))
              .attr("href", worldUrl(name))
              .children(
                Icon(h, BookOpen, "size-4 shrink-0 text-muted-foreground"),
                h.span.class(cn("truncate")).children(name),
              ),
            h.button
              .class(
                cn(
                  "flex size-9 items-center justify-center rounded-md text-muted-foreground transition-colors hover:text-foreground md:size-7",
                  isGlobal
                    ? "text-primary"
                    : "opacity-65 md:opacity-0 md:group-hover:opacity-100 focus-visible:opacity-100",
                ),
              )
              .attrs({
                type: "button",
                "aria-pressed": isGlobal ? "true" : "false",
                title: isGlobal ? "Every chat draws on it" : "Let every chat draw on it",
                "aria-label": `Global: ${name}`,
              })
              .on("click", WorldsMessage.ToggledGlobal({ name, global: !isGlobal }))
              .children(Icon(h, Globe, "size-4")),
          );
      }),
    );

const matchesFilter = (entry: Entry, needle: string): boolean => {
  if (needle === "") return true;
  return (
    text(entry, "comment").toLowerCase().includes(needle) ||
    text(entry, "content").toLowerCase().includes(needle) ||
    keys(entry, "key").some((key) => key.toLowerCase().includes(needle)) ||
    keys(entry, "keysecondary").some((key) => key.toLowerCase().includes(needle))
  );
};

const WorldActions = (h: H, name: string, model: WorldsModel, compact: boolean) => [
  model.renaming === null &&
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
        model.confirmingDelete && "bg-destructive/15 text-destructive",
      ),
    )
    .attrs({
      type: "button",
      title: model.confirmingDelete ? "Click again to delete" : "Delete lorebook",
      "aria-label": "Delete lorebook",
    })
    .on("click", WorldsMessage.ClickedDeleteWorld())
    .children(
      Icon(h, Trash2, "size-3.5"),
      model.confirmingDelete && h.span.class(cn("text-xs")).children("Confirm"),
    ),
];

const Editor = (h: H, name: string, world: World, model: WorldsModel) => {
  const allEntries = entriesOf(world);
  const needle = model.filter.trim().toLowerCase();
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
        model.renaming !== null
          ? h.form
              .class(cn("flex min-w-0 flex-1 items-center gap-1.5 sm:flex-none"))
              .on("submit", WorldsMessage.SubmittedRename())
              .children(
                h.input
                  .class(cn(input, "min-w-0 flex-1 sm:h-8 sm:w-44"))
                  .attr("aria-label", "Rename lorebook")
                  .value(model.renaming)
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
                  .children(`${allEntries.length}`),
              ),
        model.renaming === null &&
          h.div
            .class(cn("hidden items-center gap-1 sm:flex"))
            .children(...WorldActions(h, name, model, false)),
        model.renaming === null &&
          model.draft !== null &&
          h.button
            .class(cn(quietButton, "px-2.5 sm:px-3"))
            .attr("type", "button")
            .on("click", WorldsMessage.ClickedDiscard())
            .children("Discard"),
        model.renaming === null &&
          h.button
            .class(cn(saveButton, "px-3 sm:px-4"))
            .attr("type", "button")
            .disabled(model.draft === null)
            .on("click", WorldsMessage.ClickedSave())
            .children(
              h.span.class(cn("sm:hidden")).children("Save"),
              h.span.class(cn("hidden sm:inline")).children("Save lorebook"),
            ),
      ),
    model.renaming === null &&
      h.div
        .class(
          cn(
            "flex shrink-0 items-center gap-1 border-b border-border bg-black/10 px-2 py-1 sm:hidden",
          ),
        )
        .children(...WorldActions(h, name, model, true)),
    h.div.class(cn("flex-1 overflow-y-auto")).children(
      h.div.class(cn("mx-auto flex max-w-4xl flex-col gap-2 p-3 sm:px-6 sm:py-5")).children(
        Note(h, model.error, "error"),
        Note(h, model.status),
        allEntries.length > 0 &&
          h.input
            .class(cn(input, "mb-1 sm:h-8"))
            .attrs({
              type: "search",
              enterkeyhint: "search",
              placeholder: "Filter entries by title, key, or content…",
              "aria-label": "Filter entries",
            })
            .value(model.filter)
            .on("input", ({ value }) => WorldsMessage.UpdatedFilter({ text: value })),
        ...entries.map(([uid, entry]) =>
          h.lazy(
            EntryView,
            uid,
            entry,
            uid === model.open,
            uid === model.open ? model.rawKeys : noRawKeys,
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

const view = WorldsDef.fragment((h, model: WorldsModel) => {
  const listed = AsyncResult.getOrElse(h.queries.worlds, () => ({ names: [], global: [] }));
  const name = h.props.name;
  const stored = AsyncResult.getOrElse(h.queries.world, () => undefined);
  const world = model.draft ?? stored;
  return h.main
    .class(cn(pageSurface, "flex min-w-0 flex-1 overflow-hidden"))
    .children(
      List(h, listed.names, listed.global, name, model.newName, model.nameError),
      name === null
        ? h.div
            .class(cn("m-auto hidden max-w-sm text-center text-sm text-muted-foreground md:block"))
            .children(
              "Lorebooks add facts to the prompt when their keys come up in the chat. Pick one, or make a new one.",
            )
        : AsyncResult.isFailure(h.queries.world)
          ? h.p
              .class(cn("m-auto text-destructive"))
              .attr("role", "alert")
              .children("This lorebook could not be read.")
          : world === undefined
            ? h.p.class(cn("m-auto text-muted-foreground")).children("Loading…")
            : Editor(h, name, world, model),
      Unsaved(h, { props: { dirty: model.draft !== null } }),
    );
});

const current = ($: {
  model: WorldsModel;
  queries: { world: AsyncResult.AsyncResult<World, string> };
}) => $.model.draft ?? AsyncResult.getOrElse($.queries.world, () => undefined);

/** The lorebooks: a list at the left, and the open one's entries to edit. */
export const WorldsPageNoDeps = WorldsDef.make({
  init: () => ({
    draft: null,
    open: null,
    rawKeys: {},
    filter: "",
    renaming: null,
    confirmingDelete: false,
    newName: "",
    nameError: "",
    status: "",
    error: "",
  }),
  update: {
    UpdatedNewName: ($, { text }) => $.evolve({ newName: text, nameError: "" }),
    SubmittedNewWorld: ($) => {
      const name = $.model.newName.trim();
      if (name === "") return $.model;
      const listed = AsyncResult.getOrElse($.queries.worlds, () => undefined);
      if (listed === undefined) return $.model;
      if (!validWorldName(name)) return $.evolve({ nameError: "That name is not valid." });
      if (nameTaken(name, listed.names)) return $.evolve({ nameError: "That name is taken." });
      const saved = storedName(name);
      return $.evolve({ newName: "", nameError: "", error: "" }).run(
        SaveWorld.make({ name: saved, world: { entries: {} }, created: true }),
      );
    },
    ToggledGlobal: ($, { name, global }) => {
      const listed = AsyncResult.getOrElse($.queries.worlds, () => ({ names: [], global: [] }));
      const names = global
        ? [...listed.global, name]
        : listed.global.filter((other) => other !== name);
      return $.run(PickGlobalWorlds.make({ names }));
    },
    UpdatedFilter: ($, { text }) => $.evolve({ filter: text }),
    ClickedStartRename: ($) =>
      $.props.name === null
        ? $.model
        : $.evolve({ renaming: $.props.name, confirmingDelete: false, error: "" }),
    UpdatedRenameText: ($, { text }) => $.evolve({ renaming: text }),
    CancelledRename: ($) => $.evolve({ renaming: null }),
    SubmittedRename: ($) => {
      const from = $.props.name;
      const raw = $.model.renaming?.trim() ?? "";
      if (from === null || raw === "") return $.evolve({ renaming: null });
      if (!validWorldName(raw)) return $.evolve({ error: "That name is not valid." });
      const to = storedName(raw);
      if (to === from) return $.evolve({ renaming: null });
      return $.evolve({ renaming: null, error: "", status: "" }).run(
        RenameWorld.make({ from, to }),
      );
    },
    ClickedDeleteWorld: ($) => {
      const name = $.props.name;
      if (name === null) return $.model;
      return $.model.confirmingDelete
        ? $.evolve({ confirmingDelete: false, error: "" }).run(DeleteWorld.make({ name }))
        : $.evolve({ confirmingDelete: true, renaming: null });
    },
    DeletedWorld: ($) =>
      $.evolve({ draft: null, confirmingDelete: false }).run(
        Router.push(AppRoute, AppRoute.Worlds({ search: {} })).pipe(Command.asNoop),
      ),
    ChoseImport: ($, { files }) => {
      const file = files[0];
      return file === undefined
        ? $.model
        : $.evolve({ error: "", status: "" }).run(ImportWorld.make({ file }));
    },
    ClickedEntry: ($, { uid }) =>
      $.evolve({ open: (open) => (open === uid ? null : uid), rawKeys: {} }),
    UpdatedEntry: ($, { uid, key, value }) => {
      const world = current($);
      return world === undefined
        ? $.model
        : $.evolve({ draft: withField(world, uid, key, value), status: "" });
    },
    UpdatedKeys: ($, { uid, key, text }) => {
      const world = current($);
      return world === undefined
        ? $.model
        : $.evolve({
            draft: withField(world, uid, key, splitKeys(text)),
            rawKeys: (held) => ({ ...held, [key]: text }),
            status: "",
          });
    },
    ClickedAddEntry: ($) => {
      const world = current($);
      if (world === undefined) return $.model;
      const [next, uid] = withNewEntry(world);
      return $.evolve({ draft: next, open: uid, rawKeys: {}, status: "" });
    },
    ClickedDeleteEntry: ($, { uid }) => {
      const world = current($);
      return world === undefined
        ? $.model
        : $.evolve({ draft: withoutEntry(world, uid), open: null, rawKeys: {} });
    },
    ClickedSave: ($) => {
      const name = $.props.name;
      const draft = $.model.draft;
      return name === null || draft === null
        ? $.model
        : $.evolve({ status: "", error: "" }).run(
            SaveWorld.make({ name, world: draft, created: false }),
          );
    },
    ClickedDiscard: ($) => $.evolve({ draft: null, rawKeys: {}, status: "", error: "" }),
    SucceededSave: ($) => $.evolve({ draft: null, rawKeys: {}, status: "Saved.", error: "" }),
    PickedGlobal: ($) => $.evolve({ error: "" }),
    OpenedWorld: ($, { name }) =>
      $.run(Router.push(AppRoute, AppRoute.Worlds({ search: { name } })).pipe(Command.asNoop)),
    FailedChange: ($, { reason }) => $.evolve({ error: reason, status: "" }),
  },
  head: ({ props }) => [Head.title(props.name ?? "Lorebooks")],
  view,
});

export const WorldsPage = WorldsPageNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ListWorlds.layer,
      ReadWorld.layer,
      SaveWorld.layer,
      PickGlobalWorlds.layer,
      RenameWorld.layer,
      DeleteWorld.layer,
      ImportWorld.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
