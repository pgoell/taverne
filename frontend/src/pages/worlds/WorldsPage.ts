import { Command, Component, Head, Router } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { BookOpen, FileUp, Globe, Plus, SlidersHorizontal } from "lucide";
import { Taverne } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { pageSurface } from "../../components/ui/glass.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { input, Note, quietButton } from "../../components/ui/Panel.ts";
import { Unsaved } from "../../components/unsaved/Unsaved.ts";
import { ListWorlds } from "../../queries/worlds/ListWorlds.ts";
import { ReadWorld } from "../../queries/worlds/ReadWorld.ts";
import { AppRoute } from "../../routes.ts";
import {
  DeleteWorld,
  ImportWorld,
  PickGlobalWorlds,
  RenameWorld,
  SaveWorld,
  WorldsMessage,
} from "./actions.ts";
import {
  nameTaken,
  splitKeys,
  storedName,
  validWorldName,
  type World,
  withField,
  withNewEntry,
  withoutEntry,
} from "./editor/entries.ts";
import { WorldEditor } from "./editor/WorldEditor.ts";

const WorldsModel = Schema.Struct({
  draft: Schema.NullOr(Schema.Record(Schema.String, Schema.Json)),
  open: Schema.NullOr(Schema.String),
  rawKeys: Schema.Record(Schema.String, Schema.String),
  filter: Schema.String,
  renaming: Schema.NullOr(Schema.String),
  confirmingDelete: Schema.Boolean,
  leaving: Schema.NullOr(Schema.Literals(["opening", "renaming", "deleting"])),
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
      args: ({ props, model }) =>
        props.name === null || model.leaving === "deleting" || model.leaving === "renaming"
          ? undefined
          : { name: props.name },
    },
  },
});

type H = Html.H<WorldsMessage>;

const settingsUrl = AppRoute.print(AppRoute.Settings({ search: { section: "worlds" } }));

const worldUrl = (name: string) => AppRoute.print(AppRoute.Worlds({ search: { name } }));

const List = (
  h: H,
  names: ReadonlyArray<string>,
  global: ReadonlyArray<string>,
  current: string | null,
  newName: string,
  nameError: string,
  error: string,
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
            href: settingsUrl,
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
            href: settingsUrl,
            title: "Global lorebook settings",
            "aria-label": "Global lorebook settings",
          })
          .children(Icon(h, SlidersHorizontal, "size-3.5")),
      ),
      current === null && Note(h, error, "error"),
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

const waitingLabel = (leaving: WorldsModel["leaving"]) =>
  leaving === "deleting" ? "Deleting…" : leaving === "renaming" ? "Renaming…" : "Loading…";

const Pane = (
  h: H,
  name: string | null,
  world: World | undefined,
  failed: boolean,
  model: WorldsModel,
) => {
  if (name === null) {
    return h.div
      .class(cn("m-auto hidden max-w-sm text-center text-sm text-muted-foreground md:block"))
      .children(
        "Lorebooks add facts to the prompt when their keys come up in the chat. Pick one, or make a new one.",
      );
  }
  if (failed) {
    return h.p
      .class(cn("m-auto text-destructive"))
      .attr("role", "alert")
      .children("This lorebook could not be read.");
  }
  if (world === undefined || model.leaving === "deleting" || model.leaving === "renaming") {
    return h.p.class(cn("m-auto text-muted-foreground")).children(waitingLabel(model.leaving));
  }
  return WorldEditor(h, name, world, {
    open: model.open,
    rawKeys: model.rawKeys,
    filter: model.filter,
    renaming: model.renaming,
    confirmingDelete: model.confirmingDelete,
    dirty: model.draft !== null,
    status: model.status,
    error: model.error,
  });
};

const view = WorldsDef.fragment((h, model: WorldsModel) => {
  const listed = AsyncResult.getOrElse(h.queries.worlds, () => ({ names: [], global: [] }));
  const name = h.props.name;
  const stored = AsyncResult.getOrElse(h.queries.world, () => undefined);
  return h.main
    .class(cn(pageSurface, "flex min-w-0 flex-1 overflow-hidden"))
    .children(
      List(h, listed.names, listed.global, name, model.newName, model.nameError, model.error),
      Pane(h, name, model.draft ?? stored, AsyncResult.isFailure(h.queries.world), model),
      Unsaved(h, { props: { dirty: model.draft !== null && model.leaving === null } }),
    );
});

const current = ($: {
  model: WorldsModel;
  queries: { world: AsyncResult.AsyncResult<World, string> };
}) => $.model.draft ?? AsyncResult.getOrElse($.queries.world, () => undefined);

const openWorld = (search: { readonly name?: string }) =>
  Router.push(AppRoute, AppRoute.Worlds({ search })).pipe(Command.asNoop);

/** The lorebooks: a list at the left, and the open one's entries to edit. */
export const WorldsPageNoDeps = WorldsDef.make({
  init: () => ({
    draft: null,
    open: null,
    rawKeys: {},
    filter: "",
    renaming: null,
    confirmingDelete: false,
    leaving: null,
    newName: "",
    nameError: "",
    status: "",
    error: "",
  }),
  update: {
    UpdatedNewName: ($, { text }) => $.evolve({ newName: text, nameError: "" }),
    SubmittedNewWorld: ($) => {
      if ($.model.leaving !== null) return $.model;
      const name = $.model.newName.trim();
      if (name === "") return $.model;
      const listed = AsyncResult.getOrElse($.queries.worlds, () => undefined);
      if (listed === undefined) return $.model;
      if (!validWorldName(name)) return $.evolve({ nameError: "That name is not valid." });
      if (nameTaken(name, listed.names)) return $.evolve({ nameError: "That name is taken." });
      if ($.model.draft !== null)
        return $.evolve({
          nameError: "Save or discard your changes before creating a lorebook.",
          error: "",
        });
      const saved = storedName(name);
      return $.evolve({ newName: "", nameError: "", error: "", leaving: "opening" }).run(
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
      $.props.name === null || $.model.leaving !== null
        ? $.model
        : $.evolve({ renaming: $.props.name, confirmingDelete: false, error: "" }),
    UpdatedRenameText: ($, { text }) => $.evolve({ renaming: text }),
    CancelledRename: ($) => $.evolve({ renaming: null }),
    SubmittedRename: ($) => {
      if ($.model.leaving !== null) return $.model;
      const from = $.props.name;
      const raw = $.model.renaming?.trim() ?? "";
      if (from === null || raw === "") return $.evolve({ renaming: null });
      if (!validWorldName(raw)) return $.evolve({ error: "That name is not valid." });
      const to = storedName(raw);
      if (to === from) return $.evolve({ renaming: null });
      if ($.model.draft !== null)
        return $.evolve({
          renaming: null,
          error: "Save or discard your changes before renaming.",
        });
      return $.evolve({ renaming: null, leaving: "renaming", error: "", status: "" }).run(
        RenameWorld.make({ from, to }),
      );
    },
    ClickedDeleteWorld: ($) => {
      const name = $.props.name;
      if (name === null || $.model.leaving !== null) return $.model;
      return $.model.confirmingDelete
        ? $.evolve({ confirmingDelete: false, leaving: "deleting", error: "" }).run(
            DeleteWorld.make({ name }),
          )
        : $.evolve({ confirmingDelete: true, renaming: null });
    },
    DeletedWorld: ($) => $.run(openWorld({})),
    ChoseImport: ($, { files }) => {
      const file = files[0];
      if (file === undefined || $.model.leaving !== null) return $.model;
      if ($.model.draft !== null)
        return $.evolve({
          error: "Save or discard your changes before importing a lorebook.",
          nameError: "",
          status: "",
        });
      return $.evolve({ error: "", nameError: "", status: "", leaving: "opening" }).run(
        ImportWorld.make({ file }),
      );
    },
    ClickedEntry: ($, { uid }) =>
      $.evolve({ open: (open) => (open === uid ? null : uid), rawKeys: {} }),
    UpdatedEntry: ($, { uid, key, value }) => {
      const world = current($);
      return world === undefined || $.model.leaving !== null
        ? $.model
        : $.evolve({ draft: withField(world, uid, key, value), status: "" });
    },
    UpdatedKeys: ($, { uid, key, text }) => {
      const world = current($);
      return world === undefined || $.model.leaving !== null
        ? $.model
        : $.evolve({
            draft: withField(world, uid, key, splitKeys(text)),
            rawKeys: (held) => ({ ...held, [key]: text }),
            status: "",
          });
    },
    ClickedAddEntry: ($) => {
      const world = current($);
      if (world === undefined || $.model.leaving !== null) return $.model;
      const [next, uid] = withNewEntry(world);
      return $.evolve({ draft: next, open: uid, rawKeys: {}, status: "" });
    },
    ClickedDeleteEntry: ($, { uid }) => {
      const world = current($);
      return world === undefined || $.model.leaving !== null
        ? $.model
        : $.evolve({ draft: withoutEntry(world, uid), open: null, rawKeys: {} });
    },
    ClickedSave: ($) => {
      const name = $.props.name;
      const draft = $.model.draft;
      return name === null || draft === null || $.model.leaving !== null
        ? $.model
        : $.evolve({ status: "", error: "" }).run(
            SaveWorld.make({ name, world: draft, created: false }),
          );
    },
    ClickedDiscard: ($) =>
      $.evolve({ draft: null, rawKeys: {}, status: "", error: "", nameError: "" }),
    SucceededSave: ($) =>
      $.evolve({ draft: null, rawKeys: {}, status: "Saved.", error: "", nameError: "" }),
    PickedGlobal: ($) => $.evolve({ error: "" }),
    OpenedWorld: ($, { name }) =>
      (name === $.props.name
        ? $.evolve({ leaving: null, draft: null, rawKeys: {}, open: null })
        : $
      ).run(openWorld({ name })),
    FailedChange: ($, { reason }) => $.evolve({ error: reason, status: "", leaving: null }),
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
