import { Command, Component, Head, Mount, Router } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Layer, Option } from "effect";
import { AsyncResult } from "effect/reactivity";
import type { Discover_EventAction } from "../../../api/generated.ts";
import { pictureUrl, portraitUrl, Taverne } from "../../../api/Taverne.ts";
import { Lightbox } from "../../../components/lightbox/Lightbox.ts";
import { cn } from "../../../components/ui/cn.ts";
import { glass } from "../../../components/ui/glass.ts";
import { ListCharacters } from "../../../queries/characters/ListCharacters.ts";
import { ListTags } from "../../../queries/characters/ListTags.ts";
import { type CardData, ReadCard } from "../../../queries/characters/ReadCard.ts";
import { RecentChats } from "../../../queries/chats/RecentChats.ts";
import { policyOf, ReadExternalMedia } from "../../../queries/settings/media/ReadExternalMedia.ts";
import { AppRoute } from "../../../routes.ts";
import { chatStats, chipsOf, tagsOn } from "../tagChips.ts";
import { CardStage } from "./CardView.ts";
import { ActionBar, DeckHeader, DeleteConfirmBar } from "./DeckControls.ts";
import {
  cardFields,
  classifySwipe,
  DeleteCharacter,
  DiscoverMessage,
  type DiscoverModel,
  DiscoverModelSchema,
  dwellOf,
  excludedStems,
  FavouriteCard,
  findLastUnassigned,
  initialDiscoverModel,
  LoadDeck,
  mergeQueueTail,
  NextSeed,
  RecordEvent,
  resetDeckFields,
  resolvedDeck,
  type SwipeDirection,
  UndoEvent,
  WaitSwipe,
  withoutStem,
  zeroDrag,
} from "./deck.ts";
import { type CardGestureEvent, type DeckKeyEvent, DeckKeys } from "./gestures.ts";
import { TuningPanel } from "./TuningPanel.ts";

export { DiscoverMessage };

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
  model: DiscoverModelSchema,
  message: DiscoverMessage,
  queries: {
    characters: { query: ListCharacters, args: () => ({}) },
    recent: { query: RecentChats, args: () => ({}) },
    tags: { query: ListTags, args: () => ({}) },
    media: { query: ReadExternalMedia, args: () => ({}) },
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
  const media = policyOf(
    AsyncResult.getOrElse(h.queries.media, () => undefined),
    active?.card.stem,
  );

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
          media,
          lastChatTime: active === undefined ? undefined : stats.get(active.card.stem)?.time,
          drag: model.drag,
          exiting: model.exiting,
          enteringUndo: active !== undefined && model.undoStem === active.card.stem,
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
        canUndo: model.passed.length > 0 || (model.exiting !== null && !model.busy),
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
            index: 0,
          },
          onEmit: (e) => (e._tag === "Closed" ? DiscoverMessage.ClosedLightbox() : undefined),
        }),
    );
});

const maybeRefill = (nextModel: DiscoverModel, remainingAfter: number) =>
  remainingAfter <= 5 ||
  (nextModel.mode === "for_you" && nextModel.swipesSinceSync >= 2 && remainingAfter > 2)
    ? [fetchDeckCmd(nextModel, false)]
    : [];

/** Tinder-style character discovery deck backed by the hybrid recommender and AI retagger. */
export const DiscoverPageNoDeps = DiscoverDef.make({
  init: ($) => $.set(initialDiscoverModel()).run(NextSeed.make({})),
  update: ($, message) => {
    const current = resolvedDeck($.queries.characters, $.queries.recent, $.model);
    const top = current.items[0];
    const logEvent = (model: DiscoverModel, stem: string, action: Discover_EventAction) =>
      RecordEvent.make({
        stem,
        action,
        sessionId: model.sessionId,
        dwellMs: dwellOf(model.cardShownAt),
        scrolled: model.scrolledCard,
      });

    const commitSwipe = (
      model: DiscoverModel,
      cardItem: (typeof current.items)[number] | undefined,
      remainingAfter: number,
      outcome: SwipeDirection,
    ) => {
      if (cardItem === undefined)
        return { model: { ...model, drag: zeroDrag, exiting: null }, cmds: [] };
      if (outcome === "chat") {
        const recent = AsyncResult.getOrElse($.queries.recent, () => []);
        const chat = chatStats(recent).get(cardItem.card.stem)?.chat;
        return {
          model: { ...model, busy: true, drag: zeroDrag, confirmingDelete: false },
          cmds: [
            logEvent(model, cardItem.card.stem, "chat"),
            openChatCommand(cardItem.card.stem, chat),
          ],
        };
      }
      if (outcome === "fav" && !cardItem.card.fav) {
        return {
          model: {
            ...model,
            busy: true,
            drag: zeroDrag,
            confirmingDelete: false,
            status: "",
            error: "",
          },
          cmds: [FavouriteCard.make({ stem: cardItem.card.stem, name: cardItem.card.name })],
        };
      }
      const next: DiscoverModel = {
        ...model,
        queue: model.queue.filter((item) => item.stem !== cardItem.card.stem),
        passed: [...model.passed, { stem: cardItem.card.stem, eventId: null, item: cardItem.meta }],
        swipesSinceSync: model.swipesSinceSync + 1,
        cardShownAt: Date.now(),
        scrolledCard: false,
        drag: zeroDrag,
        exiting: null,
        undoStem: null,
        confirmingDelete: false,
        status: outcome === "fav" ? `${cardItem.card.name} is already a favourite.` : "",
        error: "",
      };
      return {
        model: next,
        cmds: [logEvent(model, cardItem.card.stem, outcome), ...maybeRefill(next, remainingAfter)],
      };
    };

    const startSwipe = (outcome: SwipeDirection) => {
      if (top === undefined || $.model.busy) return $.evolve({ drag: zeroDrag });
      const activeExit = $.model.exiting;
      if (activeExit !== null && activeExit.stem === top.card.stem) {
        if (activeExit.outcome === "chat") return $.model;
        const settled = commitSwipe(
          $.model,
          top,
          Math.max(0, current.items.length - 1),
          activeExit.outcome,
        );
        const nextTarget = current.items[1];
        if (settled.model.busy || nextTarget === undefined) {
          return $.set(settled.model).run(...settled.cmds);
        }
        const id = settled.model.exitSeq + 1;
        return $.set({
          ...settled.model,
          drag: zeroDrag,
          exiting: { stem: nextTarget.card.stem, outcome, id },
          exitSeq: id,
          undoStem: null,
          confirmingDelete: false,
        }).run(...settled.cmds, WaitSwipe.make({ id }));
      }
      const id = $.model.exitSeq + 1;
      return $.evolve({
        drag: zeroDrag,
        exiting: { stem: top.card.stem, outcome, id },
        exitSeq: id,
        undoStem: null,
        confirmingDelete: false,
      }).run(WaitSwipe.make({ id }));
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
      ClickedPass: () => startSwipe("pass"),
      ClickedUndo: () => {
        if ($.model.busy) return $.model;
        if ($.model.exiting !== null) {
          return $.evolve({ exiting: null, drag: zeroDrag });
        }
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
          exiting: null,
          undoStem: last.stem,
          confirmingDelete: false,
          status: "",
          error: "",
        };
        return last.eventId !== null && last.eventId > 0
          ? $.set(next).run(UndoEvent.make({ id: last.eventId }))
          : $.set(next);
      },
      ClickedChat: () => startSwipe("chat"),
      ClickedFavourite: () => startSwipe("fav"),
      ClickedDelete: () => $.evolve({ confirmingDelete: true, exiting: null, error: "" }),
      CancelledDelete: () => $.evolve({ confirmingDelete: false }),
      ConfirmedDelete: () =>
        top === undefined || $.model.busy
          ? $.evolve({ confirmingDelete: false })
          : $.evolve({ busy: true, exiting: null, error: "", status: "" }).run(
              DeleteCharacter.make({ stem: top.card.stem, name: top.card.name }),
            ),
      MovedDrag: ({ dx, dy, allowUp }) =>
        $.model.exiting !== null
          ? $.model
          : $.evolve({
              drag: { dx, dy, allowUp, active: true },
              undoStem: null,
              confirmingDelete: false,
            }),
      EndedDrag: ({ dx, dy, allowUp }) => {
        const outcome = classifySwipe(dx, dy, allowUp);
        if (outcome !== null) return startSwipe(outcome);
        return $.evolve({ drag: zeroDrag });
      },
      CancelledDrag: () => $.evolve({ drag: zeroDrag }),
      CompletedSwipe: ({ id }) => {
        const activeExit = $.model.exiting;
        if (activeExit === null || activeExit.id !== id || $.model.busy) return $.model;
        if (top === undefined || top.card.stem !== activeExit.stem) {
          return $.evolve({ exiting: null });
        }
        const settled = commitSwipe(
          $.model,
          top,
          Math.max(0, current.items.length - 1),
          activeExit.outcome,
        );
        return $.set(settled.model).run(...settled.cmds);
      },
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
          exiting: null,
          undoStem: null,
          queue: $.model.queue.filter((q) => q.stem !== stem),
          passed: [...$.model.passed, { stem, eventId: null, item }],
          swipesSinceSync: $.model.swipesSinceSync + 1,
          cardShownAt: Date.now(),
          scrolledCard: false,
          status: `Added ${name} to favourites.`,
          error: "",
        };
        return $.set(next).run(
          logEvent($.model, stem, "fav"),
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
          logEvent($.model, stem, "delete"),
          ...maybeRefill(next, Math.max(0, current.items.length - 1)),
        );
      },
      FailedAction: ({ reason }) =>
        $.evolve({ busy: false, exiting: null, confirmingDelete: false, error: reason }),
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
      ReadExternalMedia.layer,
      ReadCard.layer,
      NextSeed.layer,
      WaitSwipe.layer,
      LoadDeck.layer,
      RecordEvent.layer,
      UndoEvent.layer,
      FavouriteCard.layer,
      DeleteCharacter.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
