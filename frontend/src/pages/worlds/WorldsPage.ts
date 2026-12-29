import { Command, Component, Head, Router } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { BookOpen, ChevronLeft, Globe, Plus, WandSparkles } from "lucide";
import { Taverne } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { glass } from "../../components/ui/glass.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { input, Note, quietButton, saveButton } from "../../components/ui/Panel.ts";
import { Unsaved } from "../../components/unsaved/Unsaved.ts";
import { ListWorlds } from "../../queries/worlds/ListWorlds.ts";
import { ReadWorld } from "../../queries/worlds/ReadWorld.ts";
import { AppRoute, assistantUrl } from "../../routes.ts";
import { PickGlobalWorlds, SaveWorld, WorldsMessage } from "./actions.ts";
import { EntryView } from "./EntryView.ts";
import {
  entriesOf,
  nameTaken,
  type World,
  withField,
  withNewEntry,
  withoutEntry,
} from "./entries.ts";

const WorldsModel = Schema.Struct({
  draft: Schema.NullOr(Schema.Record(Schema.String, Schema.Json)),
  open: Schema.NullOr(Schema.String),
  newName: Schema.String,
  taken: Schema.Boolean,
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
  taken: boolean,
) =>
  h.aside
    .class(
      cn(
        "flex w-full shrink-0 flex-col gap-1 overflow-y-auto p-3 md:w-64 md:border-r md:border-border",
        current !== null && "max-md:hidden",
      ),
    )
    .children(
      h.form
        .class(cn("mb-2 flex gap-1.5"))
        .on("submit", WorldsMessage.SubmittedNewWorld())
        .children(
          h.input
            .class(cn(input, "h-8"))
            .attrs({ placeholder: "New lorebook", "aria-label": "New lorebook name" })
            .value(newName)
            .on("input", ({ value }) => WorldsMessage.UpdatedNewName({ text: value })),
          h.button
            .class(cn(quietButton, "h-8 px-2"))
            .attrs({ type: "submit", "aria-label": "Create lorebook" })
            .disabled(newName.trim() === "")
            .children(Icon(h, Plus, "size-4")),
        ),
      taken &&
        h.p
          .class(cn("-mt-1 mb-2 px-1 text-xs text-destructive"))
          .attr("role", "alert")
          .children("That name is taken."),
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
              .class(cn("flex min-w-0 flex-1 items-center gap-2 px-2 py-1.5 text-sm"))
              .attr("href", worldUrl(name))
              .children(
                Icon(h, BookOpen, "size-4 shrink-0 text-muted-foreground"),
                h.span.class(cn("truncate")).children(name),
              ),
            h.button
              .class(
                cn(
                  "flex size-7 items-center justify-center rounded-md text-muted-foreground transition-colors hover:text-foreground",
                  isGlobal
                    ? "text-primary"
                    : "opacity-0 group-hover:opacity-100 focus-visible:opacity-100",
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

const Editor = (h: H, name: string, world: World, model: WorldsModel) => {
  const entries = entriesOf(world);
  return h.div.class(cn("flex min-w-0 flex-1 flex-col")).children(
    h.header
      .class(
        cn("flex h-14 shrink-0 items-center gap-2 border-b border-border px-3 sm:gap-3 sm:px-5"),
      )
      .children(
        h.a
          .class(cn(quietButton, "h-8 px-2 md:hidden"))
          .attrs({
            href: AppRoute.print(AppRoute.Worlds({ search: {} })),
            "aria-label": "All lorebooks",
          })
          .children(Icon(h, ChevronLeft, "size-4")),
        h.h2.class(cn("min-w-0 truncate font-serif text-lg")).children(name),
        h.span
          .class(cn("hidden text-sm text-muted-foreground sm:inline"))
          .children(`${entries.length} entries`),
        h.span.class(cn("flex-1")),
        Note(h, model.error, "error"),
        Note(h, model.status),
        h.a
          .class(quietButton)
          .attr("href", assistantUrl(undefined, { world: name }))
          .children(
            Icon(h, WandSparkles, "size-3.5 text-primary"),
            h.span.class(cn("hidden sm:inline")).children("Assistant"),
          ),
        model.draft !== null &&
          h.button
            .class(quietButton)
            .attr("type", "button")
            .on("click", WorldsMessage.ClickedDiscard())
            .children("Discard"),
        h.button
          .class(saveButton)
          .attr("type", "button")
          .disabled(model.draft === null)
          .on("click", WorldsMessage.ClickedSave())
          .children("Save lorebook"),
      ),
    h.div.class(cn("flex-1 overflow-y-auto")).children(
      h.div.class(cn("mx-auto flex max-w-4xl flex-col gap-2 p-3 sm:px-6 sm:py-5")).children(
        ...entries.map(([uid, entry]) => EntryView(h, uid, entry, uid === model.open)),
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
    .class(cn(glass, "flex min-w-0 flex-1 overflow-hidden"))
    .children(
      List(h, listed.names, listed.global, name, model.newName, model.taken),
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
  init: () => ({ draft: null, open: null, newName: "", taken: false, status: "", error: "" }),
  update: {
    UpdatedNewName: ($, { text }) => $.evolve({ newName: text, taken: false }),
    SubmittedNewWorld: ($) => {
      const name = $.model.newName.trim();
      if (name === "") return $.model;
      const listed = AsyncResult.getOrElse($.queries.worlds, () => undefined);
      return listed === undefined || nameTaken(name, listed.names)
        ? $.evolve({ taken: true })
        : $.evolve({ newName: "", error: "" }).run(
            SaveWorld.make({ name, world: { entries: {} }, created: true }),
          );
    },
    ToggledGlobal: ($, { name, global }) => {
      const listed = AsyncResult.getOrElse($.queries.worlds, () => ({ names: [], global: [] }));
      const names = global
        ? [...listed.global, name]
        : listed.global.filter((other) => other !== name);
      return $.run(PickGlobalWorlds.make({ names }));
    },
    ClickedEntry: ($, { uid }) => $.evolve({ open: (open) => (open === uid ? null : uid) }),
    UpdatedEntry: ($, { uid, key, value }) => {
      const world = current($);
      return world === undefined
        ? $.model
        : $.evolve({ draft: withField(world, uid, key, value), status: "" });
    },
    ClickedAddEntry: ($) => {
      const world = current($);
      if (world === undefined) return $.model;
      const [next, uid] = withNewEntry(world);
      return $.evolve({ draft: next, open: uid, status: "" });
    },
    ClickedDeleteEntry: ($, { uid }) => {
      const world = current($);
      return world === undefined
        ? $.model
        : $.evolve({ draft: withoutEntry(world, uid), open: null });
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
    ClickedDiscard: ($) => $.evolve({ draft: null, status: "", error: "" }),
    SucceededSave: ($) => $.evolve({ draft: null, status: "Saved.", error: "" }),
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
    Layer.mergeAll(ListWorlds.layer, ReadWorld.layer, SaveWorld.layer, PickGlobalWorlds.layer).pipe(
      Layer.provide(Taverne.layer()),
    ),
  ),
);
