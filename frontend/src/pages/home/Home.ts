import { Command, Component, Head, Router, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Option, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { FileUp, KeyRound, Link, Plus, RefreshCw } from "lucide";
import type { Characters_Entry, Connection_Shown, Keys_Provider } from "../../api/generated.ts";
import { pictureUrl, portraitUrl, Taverne, uploadOf, withReason } from "../../api/Taverne.ts";
import { ago } from "../../components/ago.ts";
import { Lightbox, LightboxState } from "../../components/lightbox/Lightbox.ts";
import { cn } from "../../components/ui/cn.ts";
import { glass } from "../../components/ui/glass.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { ListCharacters } from "../../queries/characters/ListCharacters.ts";
import { ListGroups } from "../../queries/characters/ListGroups.ts";
import { ListTags } from "../../queries/characters/ListTags.ts";
import { RecentChats } from "../../queries/chats/RecentChats.ts";
import { ListKeys, reachable } from "../../queries/settings/connection/ListKeys.ts";
import { ReadConnection } from "../../queries/settings/connection/ReadConnection.ts";
import { CharactersTag } from "../../queries/tags.ts";
import { AppRoute, chatUrl } from "../../routes.ts";
import {
  button,
  CharacterCard,
  Groups,
  grid,
  Hero,
  lastChats,
  lightboxItemOf,
  smallButton,
} from "./Gallery.ts";
import { Surprise } from "./surprise/Surprise.ts";
import { type Chip, chipsOf, dotStyle, tagsOn } from "./tagChips.ts";

const Filter = Schema.Union([
  Schema.TaggedStruct("All", {}),
  Schema.TaggedStruct("Favourites", {}),
  Schema.TaggedStruct("Tag", { tag: Schema.String }),
]);
type Filter = typeof Filter.Type;

export const HomeMessage = UiSchema.TaggedEnum({
  ClickedFilter: { filter: Filter },
  ChoseCard: { files: Schema.Array(Schema.instanceOf(File)) },
  ClickedFromUrl: {},
  UpdatedUrl: { text: Schema.String },
  SubmittedUrl: {},
  CancelledUrl: {},
  SucceededImport: { card: Schema.String },
  FailedImport: { reason: Schema.String },
  ClickedInspectImage: { state: LightboxState },
  ClosedLightbox: {},
  ClickedRetry: {},
});
type HomeMessage = typeof HomeMessage.Type;

class ImportCard extends Command.Service<ImportCard>()("home/ImportCard", {
  args: { file: Schema.instanceOf(File) },
  success: HomeMessage,
  invalidates: () => [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ file }) =>
        uploadOf(file).pipe(
          Effect.flatMap((upload) => withReason(taverne.upload.importCharacter(upload))),
          Effect.match({
            onSuccess: (answer) =>
              HomeMessage.SucceededImport({
                card: (Array.isArray(answer) ? answer[0] : answer).stem,
              }),
            onFailure: (reason) => HomeMessage.FailedImport({ reason }),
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
            onSuccess: ({ stem }) => HomeMessage.SucceededImport({ card: stem }),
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
  filter: Filter,
  notice: Schema.String,
  linking: Schema.NullOr(Schema.String),
  importing: Schema.Boolean,
  viewing: Schema.NullOr(LightboxState),
});
type HomeModel = typeof HomeModel.Type;

const filters = (chips: ReadonlyArray<Chip>): ReadonlyArray<Filter> => [
  { _tag: "All" },
  { _tag: "Favourites" },
  ...chips.map((chip): Filter => ({ _tag: "Tag", tag: chip.name })),
];

const label = (filter: Filter) =>
  filter._tag === "Tag" ? filter.tag : filter._tag === "All" ? "All" : "Favourites";

const sameFilter = (a: Filter, b: Filter) =>
  a._tag === b._tag && label(a).toLowerCase() === label(b).toLowerCase();

const keep = (filter: Filter, chips: ReadonlyArray<Chip>) => {
  const chip =
    filter._tag === "Tag"
      ? chips.find(({ name }) => name.toLowerCase() === filter.tag.toLowerCase())
      : undefined;
  return (character: Characters_Entry) =>
    filter._tag === "All" ||
    (filter._tag === "Favourites" ? character.fav : chip?.cards.has(character.stem) === true);
};

const UrlForm = (h: Html.H<HomeMessage>, url: string, importing: boolean) =>
  h.form
    .class(cn("mb-3 flex flex-wrap items-center gap-2"))
    .on("submit", HomeMessage.SubmittedUrl())
    .children(
      h.input
        .class(
          cn(
            "h-8 min-w-0 flex-1 basis-64 rounded-md border border-border bg-input px-3 text-sm outline-none focus:border-primary/50",
          ),
        )
        .attrs({
          type: "url",
          "aria-label": "Card link",
          placeholder: "A Chub, JanitorAI, RisuRealm or PNG link",
        })
        .value(url)
        .on("input", ({ value }) => HomeMessage.UpdatedUrl({ text: value }))
        .on("keydown", ({ key }) => (key === "Escape" ? HomeMessage.CancelledUrl() : undefined)),
      h.button
        .class(cn(button, "h-8 bg-primary text-primary-foreground hover:bg-primary/90"))
        .attr("type", "submit")
        .disabled(importing || url.trim() === "")
        .children(importing ? "Importing…" : "Import link"),
      h.button
        .class(smallButton)
        .attr("type", "button")
        .on("click", HomeMessage.CancelledUrl())
        .children("Cancel"),
    );

const KeyBanner = <M>(h: Html.H<M>, provider: string) =>
  h.section
    .class(
      cn(
        "flex flex-wrap items-center gap-3 rounded-xl border border-primary/30 bg-primary/10 px-4 py-3",
      ),
    )
    .attr("role", "status")
    .children(
      Icon(h, KeyRound, "size-5 shrink-0 text-primary"),
      h.p
        .class(cn("min-w-0 flex-1 text-sm"))
        .children(
          h.span.class(cn("font-semibold")).children(`Add a ${provider} key to start chatting. `),
          h.span
            .class(cn("text-muted-foreground"))
            .children("Characters only answer once taverne can reach a model."),
        ),
      h.a
        .class(cn(button, "bg-primary text-primary-foreground hover:bg-primary/90"))
        .attr("href", AppRoute.print(AppRoute.Settings({ search: { section: "connection" } })))
        .children("Add key"),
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
  },
});

const view = HomeDef.fragment((h, model: HomeModel) => {
  const missing = missingKey(h.queries.keys, h.queries.connection);
  const recent = AsyncResult.getOrElse(h.queries.recent, () => []);
  const latest = recent[0];
  const last = lastChats(recent);
  const tags = AsyncResult.getOrElse(h.queries.tags, () => []);
  const loadedCharacters = AsyncResult.getOrElse(h.queries.characters, () => []);
  const latestCard =
    latest === undefined
      ? undefined
      : loadedCharacters.find((character) => character.stem === latest.card);
  return h.main
    .class(cn(glass, "flex min-w-0 flex-1 flex-col gap-5 overflow-y-auto p-4 sm:gap-7 sm:p-7"))
    .children(
      missing !== undefined && KeyBanner(h, missing),
      latest !== undefined &&
        Hero(
          h,
          latest,
          latestCard?.modified,
          HomeMessage.ClickedInspectImage({
            state: {
              items: [
                {
                  src: pictureUrl(latest.card, latestCard?.modified),
                  preview: portraitUrl(latest.card, latestCard?.modified),
                  title: latestCard?.name ?? latest.card,
                  chatHref: chatUrl(latest.card, latest.name),
                  editHref: AppRoute.print(AppRoute.Character({ params: { card: latest.card } })),
                },
              ],
              index: 0,
            },
          }),
        ),
      (() => {
        const characters = Option.getOrUndefined(AsyncResult.value(h.queries.characters));
        if (characters === undefined) {
          if (AsyncResult.isFailure(h.queries.characters)) {
            return h.div
              .class(cn("flex flex-col items-start gap-3"))
              .attr("role", "alert")
              .children(
                h.p.class(cn("text-destructive")).children("Characters could not be loaded."),
                h.button
                  .class(
                    cn(button, "border border-border bg-muted text-foreground hover:bg-accent"),
                  )
                  .attr("type", "button")
                  .on("click", HomeMessage.ClickedRetry())
                  .children(Icon(h, RefreshCw, "size-4"), "Try again"),
              );
          }
          return h.p.class(cn("text-muted-foreground")).children("Loading characters…");
        }
        const chips = chipsOf(characters, tags);
        const shown = characters.filter(keep(model.filter, chips));
        const gallery = shown.map((character) =>
          lightboxItemOf(character, last.get(character.stem)?.chat),
        );
        return h.section.children(
          AsyncResult.isFailure(h.queries.characters) &&
            h.div
              .class(
                cn(
                  "mb-3 flex flex-wrap items-center gap-2 rounded-lg border border-destructive/30 bg-destructive/10 px-3 py-2 text-xs",
                ),
              )
              .attr("role", "alert")
              .children(
                h.span
                  .class(cn("min-w-0 flex-1 text-destructive"))
                  .children("Couldn't refresh characters."),
                h.button
                  .class(smallButton)
                  .attr("type", "button")
                  .on("click", HomeMessage.ClickedRetry())
                  .children(Icon(h, RefreshCw, "size-3.5"), "Retry"),
              ),
          h.div.class(cn("mb-3 flex flex-wrap items-center gap-2")).children(
            h.h2.class(cn("text-base font-semibold")).children("Characters"),
            h.span.class(cn("text-sm text-muted-foreground")).children(String(characters.length)),
            h.label.class(cn(smallButton, "cursor-pointer")).children(
              Icon(h, FileUp, "size-3.5"),
              "Import",
              h.input
                .class(cn("sr-only"))
                .attrs({
                  type: "file",
                  accept: ".png,.json,.charx,.byaf,image/png,application/json",
                })
                .value("")
                .on("change", ({ files }) => HomeMessage.ChoseCard({ files })),
            ),
            h.button
              .class(smallButton)
              .attr("type", "button")
              .on("click", HomeMessage.ClickedFromUrl())
              .children(Icon(h, Link, "size-3.5"), "From link"),
            h.a
              .class(smallButton)
              .attr("href", AppRoute.print(AppRoute.NewCharacter()))
              .children(Icon(h, Plus, "size-3.5"), "New"),
            Surprise(h, {
              props: {
                candidates: shown.map(({ stem, name, fav, modified }) => ({
                  stem,
                  name,
                  fav,
                  modified,
                  last: last.get(stem)?.time ?? null,
                })),
              },
            }),
            model.notice !== "" &&
              h.span
                .class(cn("text-sm text-destructive"))
                .attr("role", "alert")
                .children(model.notice),
            h.div
              .class(
                cn(
                  "-mx-4 flex w-[calc(100%+2rem)] gap-1.5 overflow-x-auto px-4 pb-1 sm:mx-0 sm:ml-auto sm:w-auto sm:max-w-full sm:flex-wrap sm:justify-end sm:overflow-visible sm:px-0 sm:pb-0",
                ),
              )
              .children(
                ...filters(chips).map((filter) =>
                  h.button
                    .class(
                      cn(
                        "inline-flex shrink-0 items-center gap-1.5 rounded-full bg-muted px-3 py-1 text-xs whitespace-nowrap text-muted-foreground transition-colors hover:text-foreground",
                        sameFilter(filter, model.filter) && "bg-primary/20 text-foreground",
                      ),
                    )
                    .attrs({
                      type: "button",
                      "aria-pressed": String(sameFilter(filter, model.filter)),
                    })
                    .on("click", HomeMessage.ClickedFilter({ filter }))
                    .children(
                      filter._tag === "Tag" &&
                        h.span
                          .class(cn("size-2 rounded-full bg-muted-foreground/50"))
                          .style(dotStyle(chips, filter.tag)),
                      label(filter),
                    ),
                ),
              ),
          ),
          model.linking !== null && UrlForm(h, model.linking, model.importing),
          h.div.class(grid).children(
            ...shown.map((character, index) => {
              const entry = last.get(character.stem);
              return CharacterCard(
                h,
                character,
                {
                  time: entry === undefined ? "" : ago(entry.time),
                  chat: entry?.chat,
                },
                tagsOn(character.stem, chips, tags),
                HomeMessage.ClickedInspectImage({
                  state: { items: gallery, index },
                }),
              );
            }),
          ),
        );
      })(),
      Option.isSome(AsyncResult.value(h.queries.characters)) &&
        Groups(
          h,
          AsyncResult.getOrElse(h.queries.groups, () => []),
        ),
      model.viewing !== null &&
        Lightbox(h, {
          key: "lightbox",
          props: { items: model.viewing.items, initialIndex: model.viewing.index },
          onEmit: { Closed: () => HomeMessage.ClosedLightbox() },
        }),
    );
});

/** The landing page: the last chat to continue, then every character as a portrait card. */
export const HomeNoDeps = HomeDef.make({
  init: () => ({
    filter: { _tag: "All" },
    notice: "",
    linking: null,
    importing: false,
    viewing: null,
  }),
  update: {
    ClickedFilter: ($, { filter }) => $.evolve({ filter }),
    ChoseCard: ($, { files }) => {
      const file = files[0];
      return file === undefined ? $.model : $.evolve({ notice: "" }).run(ImportCard.make({ file }));
    },
    ClickedFromUrl: ($) => $.evolve({ linking: (url) => url ?? "", notice: "" }),
    UpdatedUrl: ($, { text }) => $.evolve({ linking: text }),
    SubmittedUrl: ($) => {
      const url = $.model.linking?.trim() ?? "";
      return url === "" || $.model.importing
        ? $.model
        : $.evolve({ importing: true, notice: "" }).run(ImportLinked.make({ url }));
    },
    CancelledUrl: ($) => $.evolve({ linking: null }),
    SucceededImport: ($, { card }) =>
      $.evolve({ linking: null, importing: false }).run(
        Router.push(AppRoute, AppRoute.Character({ params: { card } })).pipe(Command.asNoop),
      ),
    FailedImport: ($, { reason }) => $.evolve({ notice: reason, importing: false }),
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
      ImportCard.layer,
      ImportLinked.layer,
      RetryCharacters.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
