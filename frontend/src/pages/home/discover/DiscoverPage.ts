import { Command, Component, Head, Mount, Router, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Option, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import type { Characters_Entry, Chats_RecentChat } from "../../../api/generated.ts";
import { pictureUrl, portraitUrl, Taverne, withReason } from "../../../api/Taverne.ts";
import { Lightbox } from "../../../components/lightbox/Lightbox.ts";
import { cn } from "../../../components/ui/cn.ts";
import { glass } from "../../../components/ui/glass.ts";
import { ListCharacters } from "../../../queries/characters/ListCharacters.ts";
import { ListTags } from "../../../queries/characters/ListTags.ts";
import { type CardData, ReadCard } from "../../../queries/characters/ReadCard.ts";
import { RecentChats } from "../../../queries/chats/RecentChats.ts";
import { CharactersTag } from "../../../queries/tags.ts";
import { AppRoute } from "../../../routes.ts";
import { chatStats, chipsOf, tagsOn } from "../tagChips.ts";
import {
  ActionBar,
  DeckHeader,
  DeleteConfirmBar,
  EmptyDeck,
  NextCardPeek,
  SwipeCardBody,
} from "./CardView.ts";
import { buildDeck, cardFields, classifySwipe, withoutStem } from "./deck.ts";
import { type CardGestureEvent, CardGestures, type DeckKeyEvent, DeckKeys } from "./gestures.ts";

const DeckFilterSchema = Schema.Literals(["all", "unchatted", "favourites"]);

const DragState = Schema.Struct({
  dx: Schema.Number,
  dy: Schema.Number,
  allowUp: Schema.Boolean,
  active: Schema.Boolean,
});

export const DiscoverMessage = UiSchema.TaggedEnum({
  PickedFilter: { filter: DeckFilterSchema },
  ClickedShuffle: {},
  SeededDeck: { seed: Schema.Number },
  ClickedPass: {},
  ClickedUndo: {},
  ClickedChat: {},
  ClickedFavourite: {},
  ClickedDelete: {},
  CancelledDelete: {},
  ConfirmedDelete: {},
  MovedDrag: { dx: Schema.Number, dy: Schema.Number, allowUp: Schema.Boolean },
  EndedDrag: { dx: Schema.Number, dy: Schema.Number, allowUp: Schema.Boolean },
  CancelledDrag: {},
  ClickedInspectImage: {},
  ClosedLightbox: {},
  SucceededFavourite: { stem: Schema.String, name: Schema.String },
  SucceededDelete: { stem: Schema.String, name: Schema.String },
  FailedAction: { reason: Schema.String },
});
type DiscoverMessage = typeof DiscoverMessage.Type;

class NextSeed extends Command.Service<NextSeed>()("discover/NextSeed", {
  args: {},
  success: DiscoverMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.succeed(() =>
      Effect.sync(() =>
        DiscoverMessage.SeededDeck({ seed: Math.floor(Math.random() * 0x7fffffff) || 1 }),
      ),
    ),
  );
}

class FavouriteCard extends Command.Service<FavouriteCard>()("discover/FavouriteCard", {
  args: { stem: Schema.String, name: Schema.String },
  success: DiscoverMessage,
  invalidates: () => [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ stem, name }) =>
        withReason(taverne.changeCharacter(stem, { payload: { extensions: { fav: true } } })).pipe(
          Effect.match({
            onSuccess: () => DiscoverMessage.SucceededFavourite({ stem, name }),
            onFailure: (reason) => DiscoverMessage.FailedAction({ reason }),
          }),
        );
    }),
  );
}

class DeleteCharacter extends Command.Service<DeleteCharacter>()("discover/DeleteCharacter", {
  args: { stem: Schema.String, name: Schema.String },
  success: DiscoverMessage,
  invalidates: () => [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ stem, name }) =>
        withReason(taverne.deleteCharacter(stem, { params: { chats: false } })).pipe(
          Effect.match({
            onSuccess: () => DiscoverMessage.SucceededDelete({ stem, name }),
            onFailure: (reason) => DiscoverMessage.FailedAction({ reason }),
          }),
        );
    }),
  );
}

const DiscoverModel = Schema.Struct({
  filter: DeckFilterSchema,
  seed: Schema.Number,
  passed: Schema.Array(Schema.String),
  deleted: Schema.Array(Schema.String),
  drag: DragState,
  confirmingDelete: Schema.Boolean,
  busy: Schema.Boolean,
  viewing: Schema.Boolean,
  status: Schema.String,
  error: Schema.String,
});
type DiscoverModel = typeof DiscoverModel.Type;

const zeroDrag = { dx: 0, dy: 0, allowUp: false, active: false };

const activeDeck = (
  characters: AsyncResult.AsyncResult<ReadonlyArray<Characters_Entry>, string>,
  recent: AsyncResult.AsyncResult<ReadonlyArray<Chats_RecentChat>, string>,
  model: Pick<DiscoverModel, "filter" | "seed" | "passed" | "deleted">,
) => {
  const list = AsyncResult.getOrElse(characters, () => []);
  const chats = AsyncResult.getOrElse(recent, () => []);
  const deletedSet = new Set(model.deleted);
  const full = buildDeck(list, chats, model.filter, model.seed, deletedSet);
  const excluded = new Set([...model.deleted, ...model.passed]);
  const remaining = full.filter((card) => !excluded.has(card.stem));
  return { full, remaining };
};

const gestureToMessage = (event: CardGestureEvent): DiscoverMessage => {
  if (event._tag === "Move") return DiscoverMessage.MovedDrag(event);
  if (event._tag === "End") return DiscoverMessage.EndedDrag(event);
  return DiscoverMessage.CancelledDrag();
};

const keyToMessage = (event: DeckKeyEvent): DiscoverMessage => {
  if (event === "pass") return DiscoverMessage.ClickedPass();
  if (event === "chat") return DiscoverMessage.ClickedChat();
  if (event === "fav") return DiscoverMessage.ClickedFavourite();
  return DiscoverMessage.ClickedUndo();
};

const DiscoverDef = Html.component({
  name: "DiscoverPage",
  model: DiscoverModel,
  message: DiscoverMessage,
  queries: {
    characters: { query: ListCharacters, args: () => ({}) },
    recent: { query: RecentChats, args: () => ({}) },
    tags: { query: ListTags, args: () => ({}) },
    card: {
      query: ReadCard,
      args: ({ model, queries }) => {
        const top = activeDeck(queries.characters, queries.recent, model).remaining[0];
        return top === undefined ? undefined : { card: top.stem };
      },
    },
  },
});

const dragTransform = (drag: DiscoverModel["drag"]) => {
  if (!drag.active) return {};
  const x = drag.allowUp ? drag.dx * 0.2 : drag.dx;
  const y = drag.allowUp ? Math.min(0, drag.dy) : drag.dy * 0.14;
  const angle = drag.allowUp ? 0 : Math.max(-16, Math.min(16, drag.dx * 0.045));
  return {
    transform: `translate3d(${x.toFixed(1)}px, ${y.toFixed(1)}px, 0) rotate(${angle.toFixed(2)}deg)`,
  };
};

const openChatCommand = (stem: string, chat: string | undefined) =>
  Router.push(
    AppRoute,
    AppRoute.Chat({ params: { card: stem }, search: chat === undefined ? {} : { chat } }),
  ).pipe(Command.asNoop);

const cardDataOf = (result: AsyncResult.AsyncResult<CardData, string>) =>
  Option.getOrUndefined(AsyncResult.value(result));

const view = DiscoverDef.fragment((h, model: DiscoverModel) => {
  const loaded = Option.getOrUndefined(AsyncResult.value(h.queries.characters));
  const recent = AsyncResult.getOrElse(h.queries.recent, () => []);
  const tags = AsyncResult.getOrElse(h.queries.tags, () => []);
  const stats = chatStats(recent);
  const { full, remaining } = activeDeck(h.queries.characters, h.queries.recent, model);
  const active = remaining[0];
  const next = remaining[1];
  const chips = loaded === undefined ? [] : chipsOf(loaded, tags);
  const rawDetails = cardDataOf(h.queries.card);
  const details = rawDetails === undefined ? undefined : cardFields(rawDetails);
  const loadingDetails =
    active !== undefined && rawDetails === undefined && AsyncResult.isWaiting(h.queries.card);

  return h.main
    .class(cn(glass, "flex min-w-0 flex-1 flex-col gap-3 overflow-hidden p-3 sm:gap-4 sm:p-5"))
    .onMount(
      DeckKeys({ disabled: model.viewing || model.confirmingDelete || model.busy }).pipe(
        Mount.map(keyToMessage),
      ),
    )
    .children(
      DeckHeader(h, {
        filter: model.filter,
        remaining: remaining.length,
        total: full.length,
        onFilter: (filter) => DiscoverMessage.PickedFilter({ filter }),
        onShuffle: DiscoverMessage.ClickedShuffle(),
      }),
      model.status !== "" &&
        h.p
          .class(cn("text-center text-xs text-primary"))
          .attr("role", "status")
          .children(model.status),
      model.error !== "" &&
        h.p
          .class(cn("text-center text-xs text-destructive"))
          .attr("role", "alert")
          .children(model.error),
      h.div.class(cn("relative mx-auto flex min-h-0 w-full max-w-md flex-1 flex-col")).children(
        loaded === undefined
          ? h.div
              .class(cn("flex flex-1 items-center justify-center text-sm text-muted-foreground"))
              .children(
                AsyncResult.isFailure(h.queries.characters)
                  ? "Characters could not be loaded."
                  : "Loading characters…",
              )
          : active === undefined
            ? EmptyDeck(h, {
                total: full.length,
                filter: model.filter,
                onReset: DiscoverMessage.ClickedShuffle(),
                onShowAll: DiscoverMessage.PickedFilter({ filter: "all" }),
              })
            : h.div.class(cn("relative min-h-0 flex-1")).children(
                next !== undefined && NextCardPeek(h, next),
                h.article
                  .key(active.stem)
                  .class(
                    cn(
                      "relative z-10 h-full touch-pan-y overflow-y-auto overscroll-contain rounded-2xl border border-border bg-background shadow-2xl shadow-black/50",
                      !model.drag.active && "transition-transform duration-200 ease-out",
                    ),
                  )
                  .style(dragTransform(model.drag))
                  .onMount(CardGestures().pipe(Mount.map(gestureToMessage)))
                  .children(
                    SwipeCardBody(h, {
                      card: active,
                      chips: tagsOn(active.stem, chips, tags),
                      details,
                      loadingDetails,
                      lastChatTime: stats.get(active.stem)?.time,
                      drag: model.drag,
                      onInspectImage: DiscoverMessage.ClickedInspectImage(),
                    }),
                  ),
              ),
      ),
      model.confirmingDelete &&
        active !== undefined &&
        DeleteConfirmBar(h, {
          name: active.name,
          busy: model.busy,
          onConfirm: DiscoverMessage.ConfirmedDelete(),
          onCancel: DiscoverMessage.CancelledDelete(),
        }),
      ActionBar(h, {
        canUndo: model.passed.length > 0,
        hasCard: active !== undefined,
        isFav: active?.fav === true,
        busy: model.busy,
        onUndo: DiscoverMessage.ClickedUndo(),
        onPass: DiscoverMessage.ClickedPass(),
        onDelete: DiscoverMessage.ClickedDelete(),
        onFavourite: DiscoverMessage.ClickedFavourite(),
        onChat: DiscoverMessage.ClickedChat(),
      }),
      h.p
        .class(cn("hidden text-center text-[11px] text-muted-foreground sm:block"))
        .children("Drag or press ← pass · ↑ favourite · → chat · Z undo · scroll card for details"),
      model.viewing &&
        active !== undefined &&
        Lightbox(h, {
          key: `discover-lightbox:${active.stem}`,
          props: {
            items: [
              {
                src: pictureUrl(active.stem, active.modified),
                preview: portraitUrl(active.stem, active.modified),
                title: active.name,
              },
            ],
            initialIndex: 0,
          },
          onEmit: { Closed: () => DiscoverMessage.ClosedLightbox() },
        }),
    );
});

/** Tinder-style character discovery deck with scrollable profiles and directional swipes. */
export const DiscoverPageNoDeps = DiscoverDef.make({
  init: () => ({
    filter: "all",
    seed: 1,
    passed: [],
    deleted: [],
    drag: zeroDrag,
    confirmingDelete: false,
    busy: false,
    viewing: false,
    status: "",
    error: "",
  }),
  update: ($, message) => {
    const top = activeDeck($.queries.characters, $.queries.recent, $.model).remaining[0];
    const passTop = () =>
      top === undefined
        ? $.evolve({ drag: zeroDrag })
        : $.evolve({
            passed: (list) => [...list, top.stem],
            drag: zeroDrag,
            confirmingDelete: false,
            status: "",
            error: "",
          });
    const chatTop = () => {
      if (top === undefined) return $.evolve({ drag: zeroDrag });
      const recent = AsyncResult.getOrElse($.queries.recent, () => []);
      const chat = chatStats(recent).get(top.stem)?.chat;
      return $.evolve({ drag: zeroDrag, confirmingDelete: false }).run(
        openChatCommand(top.stem, chat),
      );
    };
    const favTop = () => {
      if (top === undefined || $.model.busy) return $.evolve({ drag: zeroDrag });
      if (top.fav) {
        return $.evolve({
          passed: (list) => [...list, top.stem],
          drag: zeroDrag,
          confirmingDelete: false,
          status: `${top.name} is already a favourite.`,
          error: "",
        });
      }
      return $.evolve({
        busy: true,
        drag: zeroDrag,
        confirmingDelete: false,
        status: "",
        error: "",
      }).run(FavouriteCard.make({ stem: top.stem, name: top.name }));
    };

    return DiscoverMessage.match(message, {
      PickedFilter: ({ filter }) =>
        $.evolve({
          filter,
          passed: [],
          drag: zeroDrag,
          confirmingDelete: false,
          status: "",
          error: "",
        }),
      ClickedShuffle: () =>
        $.evolve({
          passed: [],
          drag: zeroDrag,
          confirmingDelete: false,
          status: "",
          error: "",
        }).run(NextSeed.make({})),
      SeededDeck: ({ seed }) => $.evolve({ seed }),
      ClickedPass: passTop,
      ClickedUndo: () =>
        $.model.passed.length === 0
          ? $.model
          : $.evolve({
              passed: (list) => list.slice(0, -1),
              drag: zeroDrag,
              confirmingDelete: false,
              status: "",
              error: "",
            }),
      ClickedChat: chatTop,
      ClickedFavourite: favTop,
      ClickedDelete: () => $.evolve({ confirmingDelete: true, error: "" }),
      CancelledDelete: () => $.evolve({ confirmingDelete: false }),
      ConfirmedDelete: () =>
        top === undefined || $.model.busy
          ? $.evolve({ confirmingDelete: false })
          : $.evolve({ busy: true, error: "", status: "" }).run(
              DeleteCharacter.make({ stem: top.stem, name: top.name }),
            ),
      MovedDrag: ({ dx, dy, allowUp }) =>
        $.evolve({ drag: { dx, dy, allowUp, active: true }, confirmingDelete: false }),
      EndedDrag: ({ dx, dy, allowUp }) => {
        const outcome = classifySwipe(dx, dy, allowUp);
        if (outcome === "pass") return passTop();
        if (outcome === "chat") return chatTop();
        if (outcome === "fav") return favTop();
        return $.evolve({ drag: zeroDrag });
      },
      CancelledDrag: () => $.evolve({ drag: zeroDrag }),
      ClickedInspectImage: () => $.evolve({ viewing: true }),
      ClosedLightbox: () => $.evolve({ viewing: false }),
      SucceededFavourite: ({ stem, name }) =>
        $.evolve({
          busy: false,
          passed: (list) => [...list, stem],
          status: `Added ${name} to favourites.`,
          error: "",
        }),
      SucceededDelete: ({ stem, name }) =>
        $.evolve({
          busy: false,
          confirmingDelete: false,
          deleted: (list) => [...list, stem],
          passed: (list) => withoutStem(list, stem),
          status: `Deleted ${name}.`,
          error: "",
        }),
      FailedAction: ({ reason }) =>
        $.evolve({ busy: false, confirmingDelete: false, error: reason }),
    });
  },
  head: () => [Head.title("Discover")],
  view,
});

export const DiscoverPage = DiscoverPageNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ListCharacters.layer,
      RecentChats.layer,
      ListTags.layer,
      ReadCard.layer,
      NextSeed.layer,
      FavouriteCard.layer,
      DeleteCharacter.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
