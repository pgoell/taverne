import { Command, Component, Head, Mount, Router } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Layer, Option, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import {
  type Discover_DeckFilter,
  type Discover_DeckMode,
  type Discover_EventAction,
  Discover_DeckFilter as DiscoverDeckFilterSchema,
  Discover_DeckMode as DiscoverDeckModeSchema,
} from "../../../api/generated.ts";
import { pictureUrl, portraitUrl, Taverne } from "../../../api/Taverne.ts";
import { Lightbox } from "../../../components/lightbox/Lightbox.ts";
import { cn } from "../../../components/ui/cn.ts";
import { glass } from "../../../components/ui/glass.ts";
import { ListCharacters } from "../../../queries/characters/ListCharacters.ts";
import { ListTags } from "../../../queries/characters/ListTags.ts";
import { type CardData, ReadCard } from "../../../queries/characters/ReadCard.ts";
import { RecentChats } from "../../../queries/chats/RecentChats.ts";
import { AppRoute } from "../../../routes.ts";
import { chatStats, chipsOf, tagsOn } from "../tagChips.ts";
import { CardStage } from "./CardView.ts";
import { ActionBar, DeckHeader, DeleteConfirmBar } from "./DeckControls.ts";
import {
  cardFields,
  classifySwipe,
  DeleteCharacter,
  DiscoverMessage,
  FavouriteCard,
  LoadDeck,
  mergeQueueTail,
  NextSeed,
  type PassedEntry,
  PassedEntrySchema,
  type QueueItem,
  QueueItemSchema,
  RecordEvent,
  resolvedDeck,
  UndoEvent,
  withoutStem,
} from "./deck.ts";
import { type CardGestureEvent, type DeckKeyEvent, DeckKeys } from "./gestures.ts";
import { TuningPanel } from "./TuningPanel.ts";

export { DiscoverMessage };

const DragState = Schema.Struct({
  dx: Schema.Number,
  dy: Schema.Number,
  allowUp: Schema.Boolean,
  active: Schema.Boolean,
});

const DiscoverModel = Schema.Struct({
  filter: DiscoverDeckFilterSchema,
  mode: DiscoverDeckModeSchema,
  seed: Schema.Number,
  sessionId: Schema.String,
  generation: Schema.Number,
  queue: Schema.Array(QueueItemSchema),
  deckLoaded: Schema.Boolean,
  deckTotal: Schema.Number,
  passed: Schema.Array(PassedEntrySchema),
  deleted: Schema.Array(Schema.String),
  swipesSinceSync: Schema.Number,
  cardShownAt: Schema.Number,
  scrolledCard: Schema.Boolean,
  tuningOpen: Schema.Boolean,
  drag: DragState,
  confirmingDelete: Schema.Boolean,
  busy: Schema.Boolean,
  viewing: Schema.Boolean,
  status: Schema.String,
  error: Schema.String,
});
type DiscoverModel = typeof DiscoverModel.Type;

const zeroDrag = { dx: 0, dy: 0, allowUp: false, active: false };

const excludedStems = (model: Pick<DiscoverModel, "passed" | "deleted">): ReadonlyArray<string> => [
  ...model.deleted,
  ...model.passed.map((entry) => entry.stem),
];

const gestureToMessage = (event: CardGestureEvent): DiscoverMessage =>
  event._tag === "Move"
    ? DiscoverMessage.MovedDrag(event)
    : event._tag === "End"
      ? DiscoverMessage.EndedDrag(event)
      : DiscoverMessage.CancelledDrag();

const keyToMessage = (event: DeckKeyEvent): DiscoverMessage =>
  event === "pass"
    ? DiscoverMessage.ClickedPass()
    : event === "chat"
      ? DiscoverMessage.ClickedChat()
      : event === "fav"
        ? DiscoverMessage.ClickedFavourite()
        : DiscoverMessage.ClickedUndo();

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
        const top = resolvedDeck(queries.characters, queries.recent, model).items[0];
        return top === undefined ? undefined : { card: top.card.stem };
      },
    },
  },
});

const openChatCommand = (stem: string, chat: string | undefined) =>
  Router.push(
    AppRoute,
    AppRoute.Chat({ params: { card: stem }, search: chat === undefined ? {} : { chat } }),
  ).pipe(Command.asNoop);

const cardDataOf = (result: AsyncResult.AsyncResult<CardData, string>) =>
  Option.getOrUndefined(AsyncResult.value(result));

const fetchDeckCmd = (
  model: Pick<
    DiscoverModel,
    "generation" | "filter" | "mode" | "sessionId" | "seed" | "passed" | "deleted" | "queue"
  >,
  replaceAll: boolean,
) => {
  const pinned = replaceAll ? [] : model.queue.slice(0, 2).map((item) => item.stem);
  return LoadDeck.make({
    generation: model.generation,
    filter: model.filter,
    mode: model.mode,
    sessionId: model.sessionId,
    seed: model.seed,
    exclude: [...excludedStems(model), ...pinned],
    replaceAll,
  });
};

const view = DiscoverDef.fragment((h, model: DiscoverModel) => {
  const loaded = Option.getOrUndefined(AsyncResult.value(h.queries.characters));
  const recent = AsyncResult.getOrElse(h.queries.recent, () => []);
  const tags = AsyncResult.getOrElse(h.queries.tags, () => []);
  const stats = chatStats(recent);
  const { total, remainingCount, items } = resolvedDeck(
    h.queries.characters,
    h.queries.recent,
    model,
  );
  const active = items[0];
  const next = items[1];
  const chips = loaded === undefined ? [] : chipsOf(loaded, tags);
  const rawDetails = cardDataOf(h.queries.card);
  const details = rawDetails === undefined ? undefined : cardFields(rawDetails);
  const loadingDetails =
    active !== undefined && rawDetails === undefined && AsyncResult.isWaiting(h.queries.card);

  return h.main
    .class(cn(glass, "flex min-w-0 flex-1 flex-col gap-3 overflow-hidden p-3 sm:gap-4 sm:p-5"))
    .onMount(
      DeckKeys({
        disabled: model.viewing || model.confirmingDelete || model.busy || model.tuningOpen,
      }).pipe(Mount.map(keyToMessage)),
    )
    .children(
      DeckHeader(h, {
        filter: model.filter,
        mode: model.mode,
        remaining: remainingCount,
        total,
        tuningOpen: model.tuningOpen,
        onMode: (mode) => DiscoverMessage.PickedMode({ mode }),
        onFilter: (filter) => DiscoverMessage.PickedFilter({ filter }),
        onToggleTuning: DiscoverMessage.ToggledTuning(),
        onShuffle: DiscoverMessage.ClickedShuffle(),
      }),
      model.tuningOpen &&
        TuningPanel(h, {
          onEmit: {
            Closed: () => DiscoverMessage.ClosedTuning(),
            FinishedJob: ({ notice }) => DiscoverMessage.FinishedTuningJob({ notice }),
            ResetSwipes: ({ cleared }) => DiscoverMessage.ResetTuningSwipes({ cleared }),
          },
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
        CardStage(h, {
          loaded: loaded !== undefined,
          failed: AsyncResult.isFailure(h.queries.characters),
          total,
          filter: model.filter,
          active,
          next,
          chips: active === undefined ? [] : tagsOn(active.card.stem, chips, tags),
          details,
          loadingDetails,
          lastChatTime: active === undefined ? undefined : stats.get(active.card.stem)?.time,
          drag: model.drag,
          onScroll: DiscoverMessage.ScrolledCard(),
          onGesture: gestureToMessage,
          onInspectImage: DiscoverMessage.ClickedInspectImage(),
          onReset: DiscoverMessage.ClickedShuffle(),
          onShowAll: DiscoverMessage.PickedFilter({ filter: "all" }),
        }),
      ),
      model.confirmingDelete &&
        active !== undefined &&
        DeleteConfirmBar(h, {
          name: active.card.name,
          busy: model.busy,
          onConfirm: DiscoverMessage.ConfirmedDelete(),
          onCancel: DiscoverMessage.CancelledDelete(),
        }),
      ActionBar(h, {
        canUndo: model.passed.length > 0,
        hasCard: active !== undefined,
        isFav: active?.card.fav === true,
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
          key: `discover-lightbox:${active.card.stem}`,
          props: {
            items: [
              {
                src: pictureUrl(active.card.stem, active.card.modified),
                preview: portraitUrl(active.card.stem, active.card.modified),
                title: active.card.name,
              },
            ],
            initialIndex: 0,
          },
          onEmit: { Closed: () => DiscoverMessage.ClosedLightbox() },
        }),
    );
});

const dwellOf = (shownAt: number): number | null =>
  shownAt > 0 ? Math.max(0, Math.min(3_600_000, Date.now() - shownAt)) : null;

const maybeRefill = (nextModel: DiscoverModel, remainingAfter: number) =>
  remainingAfter <= 5 ||
  (nextModel.mode === "for_you" && nextModel.swipesSinceSync >= 2 && remainingAfter > 2)
    ? [fetchDeckCmd(nextModel, false)]
    : [];

const findLastUnassigned = (list: ReadonlyArray<PassedEntry>, stem: string): number => {
  for (let index = list.length - 1; index >= 0; index -= 1) {
    const entry = list[index];
    if (entry !== undefined && entry.stem === stem && entry.eventId === null) return index;
  }
  return -1;
};

const resetDeckFields = (model: DiscoverModel): DiscoverModel => ({
  ...model,
  generation: model.generation + 1,
  queue: [],
  deckLoaded: false,
  passed: [],
  swipesSinceSync: 0,
  scrolledCard: false,
  drag: zeroDrag,
  confirmingDelete: false,
  status: "",
  error: "",
});

/** Tinder-style character discovery deck backed by the hybrid recommender and AI retagger. */
export const DiscoverPageNoDeps = DiscoverDef.make({
  init: ($) =>
    $.set({
      filter: "all" as Discover_DeckFilter,
      mode: "for_you" as Discover_DeckMode,
      seed: 1,
      sessionId: "s-init",
      generation: 1,
      queue: [] as ReadonlyArray<QueueItem>,
      deckLoaded: false,
      deckTotal: 0,
      passed: [] as ReadonlyArray<PassedEntry>,
      deleted: [] as ReadonlyArray<string>,
      swipesSinceSync: 0,
      cardShownAt: 0,
      scrolledCard: false,
      tuningOpen: false,
      drag: zeroDrag,
      confirmingDelete: false,
      busy: false,
      viewing: false,
      status: "",
      error: "",
    }).run(NextSeed.make({})),
  update: ($, message) => {
    const current = resolvedDeck($.queries.characters, $.queries.recent, $.model);
    const top = current.items[0];
    const logEvent = (stem: string, action: Discover_EventAction) =>
      RecordEvent.make({
        stem,
        action,
        sessionId: $.model.sessionId,
        dwellMs: dwellOf($.model.cardShownAt),
        scrolled: $.model.scrolledCard,
      });

    const passTop = () => {
      if (top === undefined) return $.evolve({ drag: zeroDrag });
      const next: DiscoverModel = {
        ...$.model,
        queue: $.model.queue.filter((item) => item.stem !== top.card.stem),
        passed: [...$.model.passed, { stem: top.card.stem, eventId: null, item: top.meta }],
        swipesSinceSync: $.model.swipesSinceSync + 1,
        cardShownAt: Date.now(),
        scrolledCard: false,
        drag: zeroDrag,
        confirmingDelete: false,
        status: "",
        error: "",
      };
      return $.set(next).run(
        logEvent(top.card.stem, "pass"),
        ...maybeRefill(next, Math.max(0, current.items.length - 1)),
      );
    };

    const chatTop = () => {
      if (top === undefined) return $.evolve({ drag: zeroDrag });
      const recent = AsyncResult.getOrElse($.queries.recent, () => []);
      const chat = chatStats(recent).get(top.card.stem)?.chat;
      return $.evolve({ drag: zeroDrag, confirmingDelete: false }).run(
        logEvent(top.card.stem, "chat"),
        openChatCommand(top.card.stem, chat),
      );
    };

    const favTop = () => {
      if (top === undefined || $.model.busy) return $.evolve({ drag: zeroDrag });
      if (top.card.fav) {
        const next: DiscoverModel = {
          ...$.model,
          queue: $.model.queue.filter((item) => item.stem !== top.card.stem),
          passed: [...$.model.passed, { stem: top.card.stem, eventId: null, item: top.meta }],
          swipesSinceSync: $.model.swipesSinceSync + 1,
          cardShownAt: Date.now(),
          scrolledCard: false,
          drag: zeroDrag,
          confirmingDelete: false,
          status: `${top.card.name} is already a favourite.`,
          error: "",
        };
        return $.set(next).run(
          logEvent(top.card.stem, "fav"),
          ...maybeRefill(next, Math.max(0, current.items.length - 1)),
        );
      }
      return $.evolve({
        busy: true,
        drag: zeroDrag,
        confirmingDelete: false,
        status: "",
        error: "",
      }).run(FavouriteCard.make({ stem: top.card.stem, name: top.card.name }));
    };

    return DiscoverMessage.match(message, {
      PickedFilter: ({ filter }) => {
        const next = { ...resetDeckFields($.model), filter };
        return $.set(next).run(fetchDeckCmd(next, true));
      },
      PickedMode: ({ mode }) => {
        const next = { ...resetDeckFields($.model), mode };
        return $.set(next).run(fetchDeckCmd(next, true));
      },
      ToggledTuning: () => $.evolve({ tuningOpen: (open) => !open }),
      ClosedTuning: () => $.evolve({ tuningOpen: false }),
      FinishedTuningJob: ({ notice }) =>
        $.evolve({ status: notice }).run(fetchDeckCmd($.model, false)),
      ResetTuningSwipes: ({ cleared }) => {
        const next = {
          ...resetDeckFields($.model),
          status: `Cleared ${cleared} saved swipe events.`,
        };
        return $.set(next).run(fetchDeckCmd(next, true));
      },
      ClickedShuffle: () => $.set(resetDeckFields($.model)).run(NextSeed.make({})),
      SeededDeck: ({ seed, sessionId }) => {
        const next: DiscoverModel = {
          ...$.model,
          seed,
          sessionId,
          generation: $.model.generation + 1,
          queue: [],
          deckLoaded: false,
        };
        return $.set(next).run(fetchDeckCmd(next, true));
      },
      SucceededLoadDeck: ({ generation, cards, total, replaceAll, nowMs }) => {
        if (generation !== $.model.generation) return $.model;
        const excluded = new Set(excludedStems($.model));
        const nextQueue = replaceAll
          ? cards.filter((item) => !excluded.has(item.stem))
          : mergeQueueTail($.model.queue, cards, excluded, 2);
        return $.evolve({
          queue: nextQueue,
          deckLoaded: true,
          deckTotal: total,
          swipesSinceSync: 0,
          cardShownAt: $.model.cardShownAt === 0 ? nowMs : $.model.cardShownAt,
          error: "",
        });
      },
      FailedLoadDeck: ({ reason }) => $.evolve({ error: reason }),
      ScrolledCard: () => ($.model.scrolledCard ? $.model : $.evolve({ scrolledCard: true })),
      ClickedPass: passTop,
      ClickedUndo: () => {
        const last = $.model.passed[$.model.passed.length - 1];
        if (last === undefined) return $.model;
        const restored =
          last.item !== null
            ? [last.item, ...$.model.queue.filter((item) => item.stem !== last.stem)]
            : $.model.queue;
        const next: DiscoverModel = {
          ...$.model,
          passed: $.model.passed.slice(0, -1),
          queue: restored,
          cardShownAt: Date.now(),
          scrolledCard: false,
          drag: zeroDrag,
          confirmingDelete: false,
          status: "",
          error: "",
        };
        return last.eventId !== null && last.eventId > 0
          ? $.set(next).run(UndoEvent.make({ id: last.eventId }))
          : $.set(next);
      },
      ClickedChat: chatTop,
      ClickedFavourite: favTop,
      ClickedDelete: () => $.evolve({ confirmingDelete: true, error: "" }),
      CancelledDelete: () => $.evolve({ confirmingDelete: false }),
      ConfirmedDelete: () =>
        top === undefined || $.model.busy
          ? $.evolve({ confirmingDelete: false })
          : $.evolve({ busy: true, error: "", status: "" }).run(
              DeleteCharacter.make({ stem: top.card.stem, name: top.card.name }),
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
      SucceededRecordEvent: ({ stem, eventId }) => {
        if (eventId <= 0) return $.model;
        return $.evolve({
          passed: (list) => {
            const index = findLastUnassigned(list, stem);
            if (index === -1) return list;
            const copy = [...list];
            const prev = copy[index];
            if (prev !== undefined) copy[index] = { ...prev, eventId };
            return copy;
          },
        });
      },
      SucceededFavourite: ({ stem, name }) => {
        const item = $.model.queue.find((q) => q.stem === stem) ?? null;
        const next: DiscoverModel = {
          ...$.model,
          busy: false,
          queue: $.model.queue.filter((q) => q.stem !== stem),
          passed: [...$.model.passed, { stem, eventId: null, item }],
          swipesSinceSync: $.model.swipesSinceSync + 1,
          cardShownAt: Date.now(),
          scrolledCard: false,
          status: `Added ${name} to favourites.`,
          error: "",
        };
        return $.set(next).run(
          logEvent(stem, "fav"),
          ...maybeRefill(next, Math.max(0, current.items.length - 1)),
        );
      },
      SucceededDelete: ({ stem, name }) => {
        const remainingStems = withoutStem(
          $.model.queue.map((item) => item.stem),
          stem,
        );
        const next: DiscoverModel = {
          ...$.model,
          busy: false,
          confirmingDelete: false,
          deleted: [...$.model.deleted, stem],
          passed: $.model.passed.filter((entry) => entry.stem !== stem),
          queue: $.model.queue.filter((item) => remainingStems.includes(item.stem)),
          swipesSinceSync: $.model.swipesSinceSync + 1,
          cardShownAt: Date.now(),
          scrolledCard: false,
          status: `Deleted ${name}.`,
          error: "",
        };
        return $.set(next).run(
          logEvent(stem, "delete"),
          ...maybeRefill(next, Math.max(0, current.items.length - 1)),
        );
      },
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
      LoadDeck.layer,
      RecordEvent.layer,
      UndoEvent.layer,
      FavouriteCard.layer,
      DeleteCharacter.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
