import { Command, Component, Head, Mount, Router, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Option, Queue, Schema, Stream } from "effect";
import { AsyncResult } from "effect/reactivity";
import { FileUp, Flame, Link, Plus } from "lucide";
import type {
  Characters_Entry,
  Connection_Shown,
  Keys_Provider,
  Tags_Shown,
} from "../../api/generated.ts";
import { Taverne, uploadOf, withReason } from "../../api/Taverne.ts";
import { ago } from "../../components/ago/ago.ts";
import { Lightbox, LightboxState, lightboxKey } from "../../components/lightbox/Lightbox.ts";
import { RecentStrip } from "../../components/Rail.ts";
import { cn } from "../../components/ui/cn.ts";
import { pageSurface } from "../../components/ui/glass.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { ListCharacters } from "../../queries/characters/ListCharacters.ts";
import { ListGroups } from "../../queries/characters/ListGroups.ts";
import { ListTags } from "../../queries/characters/ListTags.ts";
import { RecentChats } from "../../queries/chats/RecentChats.ts";
import { ListKeys, reachable } from "../../queries/settings/connection/ListKeys.ts";
import { ReadConnection } from "../../queries/settings/connection/ReadConnection.ts";
import { ListPersonas } from "../../queries/settings/ListPersonas.ts";
import { ListDisplayScripts } from "../../queries/settings/media/ListDisplayScripts.ts";
import { policyOf, ReadExternalMedia } from "../../queries/settings/media/ReadExternalMedia.ts";
import { CharactersTag, orUndefined } from "../../queries/tags.ts";
import { AppRoute } from "../../routes.ts";
import { personaFor, userNameOf } from "../chat/persona/Persona.ts";
import {
  CharacterCard,
  CharactersError,
  DropOverlay,
  EmptyLibrary,
  Groups,
  grid,
  Hero,
  KeyBanner,
  LibraryControls,
  lightboxItemOf,
  RefreshBanner,
  smallButton,
  UrlForm,
} from "./Gallery.ts";
import { Surprise } from "./surprise/Surprise.ts";
import {
  type ChatStats,
  type Chip,
  chatStats,
  chipsOf,
  filterAndSort,
  isCardFile,
  manualImportHint,
  recentOthersOf,
  tagsByCard,
  toggleTag,
} from "./tagChips.ts";

const SortOrderSchema = Schema.Literals(["recent", "name", "modified", "messages"]);

export const HomeMessage = UiSchema.TaggedEnum({
  UpdatedQuery: { text: Schema.String },
  PickedSort: { sort: SortOrderSchema },
  ClearedFilters: {},
  ToggledFavourites: {},
  ToggledTag: { tag: Schema.String },
  ToggledMoreTags: {},
  ChoseCard: { files: Schema.Array(Schema.instanceOf(File)) },
  ChangedDragging: { active: Schema.Boolean },
  ClickedFromUrl: {},
  UpdatedUrl: { text: Schema.String },
  SubmittedUrl: {},
  CancelledUrl: {},
  SucceededImport: { cards: Schema.Array(Schema.String), errors: Schema.Array(Schema.String) },
  FailedImport: { reason: Schema.String },
  ClickedInspectImage: { state: LightboxState },
  ClosedLightbox: {},
  ClickedRetry: {},
});
type HomeMessage = typeof HomeMessage.Type;

class ImportCards extends Command.Service<ImportCards>()("home/ImportCards", {
  args: { files: Schema.Array(Schema.instanceOf(File)) },
  success: HomeMessage,
  invalidates: () => [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ files }) =>
        Effect.forEach(files, (file) =>
          uploadOf(file).pipe(
            Effect.flatMap((upload) => withReason(taverne.upload.importCharacter(upload))),
            Effect.match({
              onSuccess: (answer) => ({
                ok: true as const,
                card: (Array.isArray(answer) ? answer[0] : answer).stem,
              }),
              onFailure: (reason) => ({ ok: false as const, reason: `${file.name}: ${reason}` }),
            }),
          ),
        ).pipe(
          Effect.map((results) => {
            const cards = results.filter((item) => item.ok).map((item) => item.card);
            const errors = results.filter((item) => !item.ok).map((item) => item.reason);
            return HomeMessage.SucceededImport({ cards, errors });
          }),
        );
    }),
  );
}

class ImportLinked extends Command.Service<ImportLinked>()("home/ImportLinked", {
  args: { url: Schema.String },
  success: HomeMessage,
  invalidates: () => [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ url }) =>
        withReason(taverne.importCharacterUrl({ payload: { url } })).pipe(
          Effect.match({
            onSuccess: ({ stem }) => HomeMessage.SucceededImport({ cards: [stem], errors: [] }),
            onFailure: (reason) => HomeMessage.FailedImport({ reason }),
          }),
        );
    }),
  );
}

class RetryCharacters extends Command.Service<RetryCharacters>()("home/RetryCharacters", {
  invalidates: () => [CharactersTag],
}) {
  static readonly layer = this.toLayer(() => Effect.void);
}

const HomeModel = Schema.Struct({
  query: Schema.String,
  sort: SortOrderSchema,
  favourites: Schema.Boolean,
  selectedTags: Schema.Array(Schema.String),
  tagsExpanded: Schema.Boolean,
  dragging: Schema.Boolean,
  status: Schema.String,
  notice: Schema.String,
  linking: Schema.NullOr(Schema.String),
  importing: Schema.Boolean,
  viewing: Schema.NullOr(LightboxState),
});
type HomeModel = typeof HomeModel.Type;

const actionButton = cn(smallButton, "max-sm:border max-sm:border-border max-sm:bg-muted/60");

const hasFiles = (event: DragEvent): boolean =>
  event.dataTransfer !== null && Array.from(event.dataTransfer.types).includes("Files");

const DropCards = Mount.makeStream("DropCards", {}, (node: HTMLElement) =>
  Stream.callback<HomeMessage>((queue) =>
    Effect.acquireRelease(
      Effect.sync(() => {
        let depth = 0;
        const set = (active: boolean) =>
          Queue.offerUnsafe(queue, HomeMessage.ChangedDragging({ active }));
        const onEnter = (e: DragEvent) => {
          if (!hasFiles(e)) return;
          e.preventDefault();
          if (++depth === 1) set(true);
        };
        const onOver = (e: DragEvent) => hasFiles(e) && e.preventDefault();
        const onLeave = (e: DragEvent) => {
          if (!hasFiles(e)) return;
          depth = Math.max(0, depth - 1);
          if (depth === 0) set(false);
        };
        const onDrop = (e: DragEvent) => {
          if (!hasFiles(e)) return;
          e.preventDefault();
          depth = 0;
          set(false);
          const files = e.dataTransfer ? Array.from(e.dataTransfer.files) : [];
          if (files.length > 0) Queue.offerUnsafe(queue, HomeMessage.ChoseCard({ files }));
        };
        const ev = [
          ["dragenter", onEnter],
          ["dragover", onOver],
          ["dragleave", onLeave],
          ["drop", onDrop],
        ] as const;
        for (const [k, fn] of ev) node.addEventListener(k, fn);
        return () => {
          for (const [k, fn] of ev) node.removeEventListener(k, fn);
        };
      }),
      (cleanup) => Effect.sync(cleanup),
    ),
  ),
);

/** The name of the connected provider when it has no key to send with, once both are known. */
const missingKey = (
  keys: AsyncResult.AsyncResult<ReadonlyArray<Keys_Provider>, string>,
  connection: AsyncResult.AsyncResult<Connection_Shown, string>,
): string | undefined => {
  if (!AsyncResult.isSuccess(keys) || !AsyncResult.isSuccess(connection)) return undefined;
  const { provider, providers } = connection.value;
  if (reachable(keys.value, provider)) return undefined;
  return providers.find(({ id }) => id === provider)?.name ?? provider;
};

const HomeDef = Html.component({
  name: "Home",
  model: HomeModel,
  message: HomeMessage,
  queries: {
    characters: { query: ListCharacters, args: () => ({}) },
    recent: { query: RecentChats, args: () => ({}) },
    keys: { query: ListKeys, args: () => ({}) },
    connection: { query: ReadConnection, args: () => ({}) },
    groups: { query: ListGroups, args: () => ({}) },
    tags: { query: ListTags, args: () => ({}) },
    personas: { query: ListPersonas, args: () => ({}) },
    media: { query: ReadExternalMedia, args: () => ({}) },
    display: {
      query: ListDisplayScripts,
      args: ({ queries }) => {
        const latest = AsyncResult.getOrElse(queries.recent, () => [])[0];
        return latest === undefined ? undefined : { card: latest.card };
      },
    },
  },
});

const CharacterGrid = (
  h: Html.H<HomeMessage>,
  options: {
    readonly shown: ReadonlyArray<Characters_Entry>;
    readonly total: number;
    readonly gallery: ReadonlyArray<ReturnType<typeof lightboxItemOf>>;
    readonly stats: ReadonlyMap<string, ChatStats>;
    readonly chips: ReadonlyArray<Chip>;
    readonly tags: ReadonlyArray<Tags_Shown>;
  },
) => {
  if (options.shown.length === 0 && options.total > 0)
    return EmptyLibrary(h, HomeMessage.ClearedFilters());
  const onCard = tagsByCard(options.chips, options.tags);
  return h.div.class(grid).children(
    ...options.shown.map((character, index) => {
      const entry = options.stats.get(character.stem);
      return CharacterCard(
        h,
        character,
        {
          time: entry === undefined || entry.time === null ? "" : ago(entry.time),
          chat: entry?.chat,
        },
        onCard.get(character.stem) ?? [],
        HomeMessage.ClickedInspectImage({
          state: { items: options.gallery, index },
        }),
      );
    }),
  );
};

const view = HomeDef.fragment((h, model: HomeModel) => {
  const missing = missingKey(h.queries.keys, h.queries.connection);
  const recent = AsyncResult.getOrElse(h.queries.recent, () => []);
  const latest = recent[0];
  const stats = chatStats(recent);
  const tags = AsyncResult.getOrElse(h.queries.tags, () => []);
  const loaded = AsyncResult.getOrElse(h.queries.characters, () => []);
  const latestCard = latest && loaded.find((c) => c.stem === latest.card);
  const recentOthers = recentOthersOf(recent, loaded, latest?.card);
  return h.main
    .class(
      cn(
        pageSurface,
        "flex min-w-0 flex-1 flex-col gap-4 overflow-y-auto p-3.5 scrollbar-none sm:gap-7 sm:p-7",
      ),
    )
    .onMount(DropCards())
    .children(
      model.dragging && DropOverlay(h),
      missing !== undefined && KeyBanner(h, missing),
      latest !== undefined &&
        Hero(
          h,
          latest,
          latestCard?.name ?? latest.card,
          latestCard?.modified,
          {
            media: policyOf(orUndefined(h.queries.media), latest.card),
            display: {
              scripts: orUndefined(h.queries.display)?.scripts ?? [],
              char: latestCard?.name ?? latest.card,
              user: userNameOf(personaFor(orUndefined(h.queries.personas), null)),
            },
          },
          HomeMessage.ClickedInspectImage({
            state: {
              items: [
                lightboxItemOf(latestCard ?? { stem: latest.card, name: latest.card }, latest.name),
              ],
              index: 0,
            },
          }),
        ),
      recentOthers.length > 0 &&
        h.div
          .class(cn("md:hidden"))
          .children(RecentStrip(h, recentOthers, { title: "Jump back in" })),
      (() => {
        const characters = Option.getOrUndefined(AsyncResult.value(h.queries.characters));
        if (characters === undefined) {
          return AsyncResult.isFailure(h.queries.characters)
            ? CharactersError(h, HomeMessage.ClickedRetry())
            : h.p.class(cn("text-muted-foreground")).children("Loading characters…");
        }
        const chips = chipsOf(characters, tags);
        const shown = filterAndSort(characters, chips, stats, {
          query: model.query,
          favourites: model.favourites,
          tags: model.selectedTags,
          sort: model.sort,
        });
        const gallery = shown.map((character) =>
          lightboxItemOf(character, stats.get(character.stem)?.chat),
        );
        const countLabel =
          shown.length === characters.length
            ? String(characters.length)
            : `${shown.length} / ${characters.length}`;
        return h.section.children(
          AsyncResult.isFailure(h.queries.characters) &&
            RefreshBanner(h, HomeMessage.ClickedRetry()),
          h.div.class(cn("mb-3 flex flex-wrap items-center gap-1.5 sm:gap-2")).children(
            h.h2.class(cn("text-base font-semibold")).children("Characters"),
            h.span
              .class(cn("mr-auto text-sm text-muted-foreground tabular-nums sm:mr-0"))
              .children(countLabel),
            h.a
              .class(
                cn(
                  "inline-flex h-9 items-center gap-1.5 rounded-md px-2.5 text-xs font-medium text-primary transition-colors hover:bg-primary/15 sm:order-5 sm:h-7",
                ),
              )
              .attr("href", AppRoute.print(AppRoute.Discover()))
              .children(Icon(h, Flame, "size-3.5"), "Swipe"),
            Surprise(h, {
              props: {
                candidates: shown.map(({ stem, name, fav, modified }) => ({
                  stem,
                  name,
                  fav,
                  modified,
                  last: stats.get(stem)?.time ?? null,
                })),
              },
            }),
            h.div.class(cn("flex w-full items-center gap-1.5 sm:contents")).children(
              h.label.class(cn(actionButton, "cursor-pointer")).children(
                Icon(h, FileUp, "size-3.5"),
                model.importing ? "Importing…" : "Import",
                h.input
                  .class(cn("sr-only"))
                  .attrs({
                    type: "file",
                    multiple: "",
                    accept: ".png,.json,.charx,.byaf,image/png,application/json",
                  })
                  .value("")
                  .on("change", ({ files }) => HomeMessage.ChoseCard({ files })),
              ),
              h.button
                .class(actionButton)
                .attr("type", "button")
                .on("click", HomeMessage.ClickedFromUrl())
                .children(Icon(h, Link, "size-3.5"), "From link"),
              h.a
                .class(actionButton)
                .attr("href", AppRoute.print(AppRoute.NewCharacter()))
                .children(Icon(h, Plus, "size-3.5"), "New"),
            ),
            model.status !== "" &&
              h.span
                .class(cn("text-xs text-primary sm:order-7"))
                .attr("role", "status")
                .children(model.status),
            model.notice !== "" &&
              h.span
                .class(cn("text-xs text-destructive sm:order-8"))
                .attr("role", "alert")
                .children(model.notice),
          ),
          LibraryControls(h, {
            query: model.query,
            sort: model.sort,
            favourites: model.favourites,
            selectedTags: model.selectedTags,
            tagsExpanded: model.tagsExpanded,
            chips,
            onQuery: (text) => HomeMessage.UpdatedQuery({ text }),
            onSort: (sort) => HomeMessage.PickedSort({ sort }),
            onClear: HomeMessage.ClearedFilters(),
            onToggleFavourites: HomeMessage.ToggledFavourites(),
            onToggleTag: (tag) => HomeMessage.ToggledTag({ tag }),
            onToggleMoreTags: HomeMessage.ToggledMoreTags(),
          }),
          model.linking !== null &&
            UrlForm(h, {
              url: model.linking,
              importing: model.importing,
              onSubmit: HomeMessage.SubmittedUrl(),
              onInput: (text) => HomeMessage.UpdatedUrl({ text }),
              onCancel: HomeMessage.CancelledUrl(),
            }),
          CharacterGrid(h, {
            shown,
            total: characters.length,
            gallery,
            stats,
            chips,
            tags,
          }),
        );
      })(),
      Option.isSome(AsyncResult.value(h.queries.characters)) &&
        Groups(
          h,
          AsyncResult.getOrElse(h.queries.groups, () => []),
        ),
      model.viewing !== null &&
        Lightbox(h, {
          key: lightboxKey(model.viewing),
          props: { items: model.viewing.items, index: model.viewing.index },
          onEmit: {
            Closed: () => HomeMessage.ClosedLightbox(),
            RequestedIndex: ({ index }) =>
              HomeMessage.ClickedInspectImage({
                state: { items: model.viewing?.items ?? [], index },
              }),
          },
        }),
    );
});

/** The landing page: the last chat to continue, then every character as a portrait card. */
export const HomeNoDeps = HomeDef.make({
  init: () => ({
    query: "",
    sort: "recent",
    favourites: false,
    selectedTags: [],
    tagsExpanded: false,
    dragging: false,
    status: "",
    notice: "",
    linking: null,
    importing: false,
    viewing: null,
  }),
  update: {
    UpdatedQuery: ($, { text }) => $.evolve({ query: text }),
    PickedSort: ($, { sort }) => $.evolve({ sort }),
    ClearedFilters: ($) => $.evolve({ query: "", favourites: false, selectedTags: [] }),
    ToggledFavourites: ($) => $.evolve({ favourites: (on) => !on }),
    ToggledTag: ($, { tag }) => $.evolve({ selectedTags: (selected) => toggleTag(selected, tag) }),
    ToggledMoreTags: ($) => $.evolve({ tagsExpanded: (open) => !open }),
    ChangedDragging: ($, { active }) => $.evolve({ dragging: active }),
    ChoseCard: ($, { files }) => {
      if ($.model.importing) return $.model;
      const supported = files.filter(isCardFile);
      if (supported.length === 0) {
        return files.length === 0
          ? $.model
          : $.evolve({
              notice: "Only .png, .json, .charx, and .byaf character cards can be imported.",
              status: "",
            });
      }
      return $.evolve({ importing: true, notice: "", status: "" }).run(
        ImportCards.make({ files: supported }),
      );
    },
    ClickedFromUrl: ($) => $.evolve({ linking: (url) => url ?? "", notice: "", status: "" }),
    UpdatedUrl: ($, { text }) => $.evolve({ linking: text }),
    SubmittedUrl: ($) => {
      const url = $.model.linking?.trim() ?? "";
      return url === "" || $.model.importing || manualImportHint(url) !== null
        ? $.model
        : $.evolve({ importing: true, notice: "", status: "" }).run(ImportLinked.make({ url }));
    },
    CancelledUrl: ($) => $.evolve({ linking: null }),
    SucceededImport: ($, { cards, errors }) => {
      const notice = errors.join(" - ");
      if (cards.length === 1 && errors.length === 0 && cards[0] !== undefined) {
        return $.evolve({ linking: null, importing: false, notice: "", status: "" }).run(
          Router.push(AppRoute, AppRoute.Character({ params: { card: cards[0] } })).pipe(
            Command.asNoop,
          ),
        );
      }
      const status =
        cards.length > 0
          ? `Imported ${cards.length} ${cards.length === 1 ? "character" : "characters"}.`
          : "";
      return $.evolve({ linking: null, importing: false, status, notice });
    },
    FailedImport: ($, { reason }) => $.evolve({ notice: reason, status: "", importing: false }),
    ClickedInspectImage: ($, { state }) => $.evolve({ viewing: state }),
    ClosedLightbox: ($) => $.evolve({ viewing: null }),
    ClickedRetry: ($) => $.run(RetryCharacters.make({})),
  },
  head: () => [Head.title("Home")],
  view,
});

export const Home = HomeNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ListCharacters.layer,
      RecentChats.layer,
      ListKeys.layer,
      ReadConnection.layer,
      ListGroups.layer,
      ListTags.layer,
      ListPersonas.layer,
      ReadExternalMedia.layer,
      ListDisplayScripts.layer,
      ImportCards.layer,
      ImportLinked.layer,
      RetryCharacters.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
