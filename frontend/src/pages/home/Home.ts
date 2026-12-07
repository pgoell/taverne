import { Command, Component, Head, Router, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { FileUp, KeyRound, Link, Pencil, Plus, Star } from "lucide";
import type {
  Characters_Entry,
  Chats_RecentChat,
  Connection_Shown,
  Keys_Provider,
} from "../../api/generated.ts";
import { portraitUrl, Taverne, uploadOf, withReason } from "../../api/Taverne.ts";
import { ago, timeOf } from "../../components/ago.ts";
import { cn } from "../../components/ui/cn.ts";
import { glass } from "../../components/ui/glass.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { ListCharacters } from "../../queries/characters/ListCharacters.ts";
import { type Group, ListGroups } from "../../queries/characters/ListGroups.ts";
import { ListTags } from "../../queries/characters/ListTags.ts";
import { RecentChats } from "../../queries/chats/RecentChats.ts";
import { ListKeys, reachable } from "../../queries/settings/connection/ListKeys.ts";
import { ReadConnection } from "../../queries/settings/connection/ReadConnection.ts";
import { CharactersTag } from "../../queries/tags.ts";
import { AppRoute, chatUrl } from "../../routes.ts";
import { GroupCard } from "../characters/GroupCard.ts";
import { Snippet } from "./Snippet.ts";
import { Surprise } from "./surprise/Surprise.ts";
import { type Chip, chipStyle, chipsOf, dotStyle, tagsOn } from "./tagChips.ts";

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

const HomeModel = Schema.Struct({
  filter: Filter,
  notice: Schema.String,
  linking: Schema.NullOr(Schema.String),
  importing: Schema.Boolean,
});
type HomeModel = typeof HomeModel.Type;

const picture = (card: string) => ({ "--picture": `url("${portraitUrl(card)}")` });

const button = cn(
  "inline-flex h-9 items-center gap-2 rounded-md px-4 text-sm font-semibold transition-colors",
);

const Hero = <M>(h: Html.H<M>, chat: Chats_RecentChat) =>
  h.section
    .class(
      cn(
        "relative flex min-h-56 shrink-0 items-end gap-6 overflow-hidden rounded-xl bg-cover bg-[center_30%] bg-(image:--picture) p-4 sm:h-64 sm:p-6",
      ),
    )
    .style(picture(chat.card))
    .children(
      h.div.class(cn("absolute inset-0 bg-linear-to-r from-background from-30% to-background/30")),
      h.div
        .class(
          cn(
            "relative hidden aspect-[2/3] w-36 shrink-0 rounded-lg sm:block bg-cover bg-center bg-(image:--picture) shadow-2xl shadow-black/60",
          ),
        )
        .style(picture(chat.card)),
      h.div
        .class(cn("relative min-w-0"))
        .children(
          h.p
            .class(cn("text-xs text-muted-foreground"))
            .children(
              [
                "Continue",
                ago(chat.last_date),
                `${chat.messages} ${chat.messages === 1 ? "message" : "messages"}`,
              ]
                .filter((part) => part !== "")
                .join(" · "),
            ),
          h.h1.class(cn("mt-1 mb-2 font-serif text-3xl sm:text-4xl")).children(chat.card),
          h.p
            .class(cn("mb-4 line-clamp-2 max-w-xl leading-relaxed text-foreground/85"))
            .children(...Snippet(h, chat.last_message)),
          h.a
            .class(cn(button, "bg-primary text-primary-foreground hover:bg-primary/90"))
            .attr("href", chatUrl(chat.card))
            .children("Continue chat"),
        ),
    );

const CharacterCard = <M>(
  h: Html.H<M>,
  character: Characters_Entry,
  recent: string,
  chips: ReadonlyArray<Chip>,
) =>
  h.div
    .class(
      cn(
        "group relative aspect-[2/3] overflow-hidden rounded-xl border border-border bg-muted transition hover:-translate-y-0.5 hover:border-primary/50 hover:shadow-xl hover:shadow-black/40",
      ),
    )
    .children(
      h.img.class(cn("absolute inset-0 size-full object-cover")).attrs({
        loading: "lazy",
        decoding: "async",
        src: portraitUrl(character.stem, character.modified),
        alt: "",
      }),
      h.a
        .class(cn("absolute inset-0"))
        .attrs({ href: chatUrl(character.stem), "aria-label": `Chat with ${character.name}` }),
      h.a
        .class(
          cn(
            "absolute top-2.5 left-2.5 flex size-7 items-center justify-center rounded-full bg-black/45 text-foreground transition-opacity pointer-fine:opacity-0 pointer-fine:group-hover:opacity-100 focus-visible:opacity-100 hover:bg-black/70",
          ),
        )
        .attrs({
          href: AppRoute.print(AppRoute.Character({ params: { card: character.stem } })),
          "aria-label": `Edit ${character.name}`,
          title: "Edit",
        })
        .children(Icon(h, Pencil, "size-3.5")),
      character.fav &&
        h.span
          .class(
            cn(
              "pointer-events-none absolute top-2.5 right-2.5 flex size-7 items-center justify-center rounded-full bg-black/45 text-dialogue",
            ),
          )
          .attr("aria-label", "Favourite")
          .children(Icon(h, Star, "size-3.5 fill-current")),
      h.div
        .class(
          cn(
            "pointer-events-none absolute inset-x-0 bottom-0 bg-linear-to-b from-transparent to-background/95 px-3 pt-12 pb-3",
          ),
        )
        .children(
          h.span.class(cn("block truncate font-serif text-lg")).children(character.name),
          chips.length > 0 &&
            h.span
              .class(cn("mt-1 flex gap-1 overflow-hidden"))
              .children(
                ...chips
                  .slice(0, 3)
                  .map((chip) =>
                    h.span
                      .class(
                        cn(
                          "truncate rounded-full bg-black/50 px-1.5 py-px text-[10px] leading-4 text-foreground/90",
                        ),
                      )
                      .style(chipStyle(chip))
                      .children(chip.name),
                  ),
              ),
          recent !== "" &&
            h.span
              .class(cn("mt-0.5 block truncate text-xs text-muted-foreground"))
              .children(`Chatted ${recent}`),
        ),
    );

const Groups = <M>(h: Html.H<M>, groups: ReadonlyArray<Group>) =>
  h.section.children(
    h.div.class(cn("mb-3 flex flex-wrap items-center gap-2")).children(
      h.h2.class(cn("text-base font-semibold")).children("Groups"),
      h.span.class(cn("text-sm text-muted-foreground")).children(String(groups.length)),
      h.a
        .class(smallButton)
        .attr("href", AppRoute.print(AppRoute.NewGroup()))
        .children(Icon(h, Plus, "size-3.5"), "New group"),
    ),
    groups.length > 0 &&
      h.div.class(cn(grid)).children(...groups.map((group) => GroupCard(h, group))),
  );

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

const lastChats = (chats: ReadonlyArray<Chats_RecentChat>): ReadonlyMap<string, number> => {
  const last = new Map<string, number>();
  for (const chat of chats) {
    const time = timeOf(chat.last_date);
    if (!last.has(chat.card) && !Number.isNaN(time)) last.set(chat.card, time);
  }
  return last;
};

const grid = cn(
  "grid grid-cols-[repeat(auto-fill,minmax(9rem,1fr))] gap-3 sm:grid-cols-[repeat(auto-fill,minmax(10.5rem,1fr))] sm:gap-4",
);

const smallButton = cn(
  "inline-flex h-7 items-center gap-1.5 rounded-md px-2.5 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
);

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
  return h.main
    .class(cn(glass, "flex min-w-0 flex-1 flex-col gap-5 overflow-y-auto p-4 sm:gap-7 sm:p-7"))
    .children(
      missing !== undefined && KeyBanner(h, missing),
      latest !== undefined && Hero(h, latest),
      AsyncResult.match(h.queries.characters, {
        onInitial: () => h.p.class(cn("text-muted-foreground")).children("Loading characters…"),
        onFailure: ({ cause }) =>
          h.p.class(cn("text-destructive")).attr("role", "alert").children(String(cause)),
        onSuccess: ({ value: characters }) => {
          const chips = chipsOf(characters, tags);
          const shown = characters.filter(keep(model.filter, chips));
          return h.section.children(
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
                    last: last.get(stem) ?? null,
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
              ...shown.map((character) => {
                const time = last.get(character.stem);
                return CharacterCard(
                  h,
                  character,
                  time === undefined ? "" : ago(time),
                  tagsOn(character.stem, chips, tags),
                );
              }),
            ),
          );
        },
      }),
      AsyncResult.isSuccess(h.queries.characters) &&
        Groups(
          h,
          AsyncResult.getOrElse(h.queries.groups, () => []),
        ),
    );
});

/** The landing page: the last chat to continue, then every character as a portrait card. */
export const HomeNoDeps = HomeDef.make({
  init: () => ({ filter: { _tag: "All" }, notice: "", linking: null, importing: false }),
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
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
