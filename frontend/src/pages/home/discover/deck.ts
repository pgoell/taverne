import { Command, UiSchema } from "@effect/ui";
import { Duration, Effect, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import {
  type Characters_Entry,
  type Chats_RecentChat,
  Discover_DeckFilter as DiscoverDeckFilterSchema,
  Discover_DeckMode as DiscoverDeckModeSchema,
  Discover_EventAction as DiscoverEventActionSchema,
} from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import type { CardData } from "../../../queries/characters/ReadCard.ts";
import { CharactersTag } from "../../../queries/tags.ts";

const BATCH_LIMIT = 24;

/** Filter mode for which characters enter the swipe deck. */
export type DeckFilter = "all" | "unchatted" | "favourites";

/** Ordering mode for the Discover deck. */
export type DeckMode = "for_you" | "shuffle";

/** How AI-generated tags are persisted when retagging completes. */
export type ApplyMode = "recommender_only" | "merge_card_tags" | "replace_card_tags";

/** Gesture decision once a drag crosses a swipe threshold. */
export type SwipeOutcome = "pass" | "chat" | "fav" | null;

/** Non-null directional swipe action that can animate off the deck. */
export const SwipeDirectionSchema = Schema.Literals(["pass", "chat", "fav"]);
export type SwipeDirection = typeof SwipeDirectionSchema.Type;

/** Active pointer drag offset on the top card. */
export const DragStateSchema = Schema.Struct({
  dx: Schema.Number,
  dy: Schema.Number,
  allowUp: Schema.Boolean,
  active: Schema.Boolean,
});
export type DragState = typeof DragStateSchema.Type;

/** Card currently animating off the deck after a swipe or keyboard shortcut. */
export const SwipeExitSchema = Schema.Struct({
  stem: Schema.String,
  outcome: SwipeDirectionSchema,
  id: Schema.Number,
});
export type SwipeExit = typeof SwipeExitSchema.Type;

/** Resting pointer drag state. */
export const zeroDrag: DragState = { dx: 0, dy: 0, allowUp: false, active: false };

/** Ranked card entry held in the buffered Discover queue. */
export const QueueItemSchema = Schema.Struct({
  stem: Schema.String,
  score: Schema.Number,
  reason: Schema.String,
  ai_tags: Schema.Array(Schema.String),
  summary: Schema.String,
});
export type QueueItem = typeof QueueItemSchema.Type;

/** One passed card kept on the undo stack together with its server event id. */
export const PassedEntrySchema = Schema.Struct({
  stem: Schema.String,
  eventId: Schema.NullOr(Schema.Number),
  item: Schema.NullOr(QueueItemSchema),
});
export type PassedEntry = typeof PassedEntrySchema.Type;

/** Complete state model for the Discover swipe page. */
export const DiscoverModelSchema = Schema.Struct({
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
  drag: DragStateSchema,
  exiting: Schema.NullOr(SwipeExitSchema),
  exitSeq: Schema.Number,
  undoStem: Schema.NullOr(Schema.String),
  confirmingDelete: Schema.Boolean,
  busy: Schema.Boolean,
  viewing: Schema.Boolean,
  status: Schema.String,
  error: Schema.String,
});
export type DiscoverModel = typeof DiscoverModelSchema.Type;

/** Starting state for a fresh Discover session before its seed arrives. */
export const initialDiscoverModel = (): DiscoverModel => ({
  filter: "all",
  mode: "for_you",
  seed: 1,
  sessionId: "s-init",
  generation: 1,
  queue: [],
  deckLoaded: false,
  deckTotal: 0,
  passed: [],
  deleted: [],
  swipesSinceSync: 0,
  cardShownAt: 0,
  scrolledCard: false,
  tuningOpen: false,
  drag: zeroDrag,
  exiting: null,
  exitSeq: 0,
  undoStem: null,
  confirmingDelete: false,
  busy: false,
  viewing: false,
  status: "",
  error: "",
});

/** Stems already dismissed or deleted in this Discover session. */
export const excludedStems = (
  model: Pick<DiscoverModel, "passed" | "deleted">,
): ReadonlyArray<string> => [...model.deleted, ...model.passed.map((entry) => entry.stem)];

/** Bounded dwell time in milliseconds since a card was shown, or null before timing starts. */
export const dwellOf = (shownAt: number): number | null =>
  shownAt > 0 ? Math.max(0, Math.min(3_600_000, Date.now() - shownAt)) : null;

/** Resets transient queue, swipe, and notice state for a fresh deck generation. */
export const resetDeckFields = (model: DiscoverModel): DiscoverModel => ({
  ...model,
  generation: model.generation + 1,
  queue: [],
  deckLoaded: false,
  passed: [],
  swipesSinceSync: 0,
  scrolledCard: false,
  drag: zeroDrag,
  exiting: null,
  undoStem: null,
  confirmingDelete: false,
  status: "",
  error: "",
});

/** Finds the latest passed entry for `stem` whose server event id has not yet arrived. */
export const findLastUnassigned = (list: ReadonlyArray<PassedEntry>, stem: string): number => {
  for (let index = list.length - 1; index >= 0; index -= 1) {
    const entry = list[index];
    if (entry !== undefined && entry.stem === stem && entry.eventId === null) return index;
  }
  return -1;
};

/** Duration of the card fly-out transition before advancing the deck. */
export const SWIPE_EXIT_MS = 220;

/** Messages handled by `DiscoverPage`. */
export const DiscoverMessage = UiSchema.TaggedEnum({
  PickedFilter: { filter: DiscoverDeckFilterSchema },
  PickedMode: { mode: DiscoverDeckModeSchema },
  ToggledTuning: {},
  ClosedTuning: {},
  FinishedTuningJob: { notice: Schema.String },
  ResetTuningSwipes: { cleared: Schema.Number },
  ClickedShuffle: {},
  SeededDeck: { seed: Schema.Number, sessionId: Schema.String },
  SucceededLoadDeck: {
    generation: Schema.Number,
    cards: Schema.Array(QueueItemSchema),
    total: Schema.Number,
    replaceAll: Schema.Boolean,
    nowMs: Schema.Number,
  },
  FailedLoadDeck: { reason: Schema.String },
  ScrolledCard: {},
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
  CompletedSwipe: { id: Schema.Number },
  ClickedInspectImage: {},
  ClosedLightbox: {},
  SucceededRecordEvent: { stem: Schema.String, eventId: Schema.Number },
  SucceededFavourite: { stem: Schema.String, name: Schema.String },
  SucceededDelete: { stem: Schema.String, name: Schema.String },
  FailedAction: { reason: Schema.String },
});
export type DiscoverMessage = typeof DiscoverMessage.Type;

/** Waits for the card fly-out CSS transition unless reduced motion is preferred. */
export class WaitSwipe extends Command.Service<WaitSwipe>()("discover/WaitSwipe", {
  args: { id: Schema.Number },
  success: DiscoverMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.succeed(({ id }: { readonly id: number }) => {
      const reduced =
        typeof globalThis.window !== "undefined" &&
        globalThis.window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      const done = DiscoverMessage.CompletedSwipe({ id });
      return reduced
        ? Effect.succeed(done)
        : Effect.sleep(Duration.millis(SWIPE_EXIT_MS)).pipe(Effect.as(done));
    }),
  );
}

/** Generates a fresh random deck seed and Discover session identifier. */
export class NextSeed extends Command.Service<NextSeed>()("discover/NextSeed", {
  args: {},
  success: DiscoverMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.succeed(() =>
      Effect.sync(() => {
        const seed = Math.floor(Math.random() * 0x7fffffff) || 1;
        const sessionId = `s-${Date.now().toString(36)}-${seed.toString(36)}`;
        return DiscoverMessage.SeededDeck({ seed, sessionId });
      }),
    ),
  );
}

/** Fetches the next ranked batch of Discover cards from the backend recommender. */
export class LoadDeck extends Command.Service<LoadDeck>()("discover/LoadDeck", {
  args: {
    generation: Schema.Number,
    filter: DiscoverDeckFilterSchema,
    mode: DiscoverDeckModeSchema,
    sessionId: Schema.String,
    seed: Schema.Number,
    exclude: Schema.Array(Schema.String),
    replaceAll: Schema.Boolean,
  },
  success: DiscoverMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ generation, filter, mode, sessionId, seed, exclude, replaceAll }) =>
        withReason(
          taverne.discoverDeck({
            payload: {
              filter,
              mode,
              session_id: sessionId,
              seed,
              exclude,
              limit: BATCH_LIMIT,
            },
          }),
        ).pipe(
          Effect.match({
            onSuccess: (res) =>
              DiscoverMessage.SucceededLoadDeck({
                generation,
                cards: res.cards.map((card) => ({
                  stem: card.stem,
                  score: card.score,
                  reason: card.reason,
                  ai_tags: card.ai_tags,
                  summary: card.summary,
                })),
                total: res.total,
                replaceAll,
                nowMs: Date.now(),
              }),
            onFailure: (reason) => DiscoverMessage.FailedLoadDeck({ reason }),
          }),
        );
    }),
  );
}

/** Persists a Discover swipe event with dwell and scroll telemetry. */
export class RecordEvent extends Command.Service<RecordEvent>()("discover/RecordEvent", {
  args: {
    stem: Schema.String,
    action: DiscoverEventActionSchema,
    sessionId: Schema.String,
    dwellMs: Schema.NullOr(Schema.Number),
    scrolled: Schema.Boolean,
  },
  success: DiscoverMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ stem, action, sessionId, dwellMs, scrolled }) =>
        withReason(
          taverne.recordDiscoverEvent({
            payload: { stem, action, session_id: sessionId, dwell_ms: dwellMs, scrolled },
          }),
        ).pipe(
          Effect.match({
            onSuccess: (res) => DiscoverMessage.SucceededRecordEvent({ stem, eventId: res.id }),
            onFailure: () => DiscoverMessage.SucceededRecordEvent({ stem, eventId: -1 }),
          }),
        );
    }),
  );
}

/** Retracts a previously recorded Discover swipe event on undo. */
export class UndoEvent extends Command.Service<UndoEvent>()("discover/UndoEvent", {
  args: { id: Schema.Number },
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ id }) => taverne.undoDiscoverEvent(id, {}).pipe(Effect.ignore);
    }),
  );
}

/** Marks the active character as a favourite. */
export class FavouriteCard extends Command.Service<FavouriteCard>()("discover/FavouriteCard", {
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

/** Permanently deletes the active character card while keeping its chat logs. */
export class DeleteCharacter extends Command.Service<DeleteCharacter>()(
  "discover/DeleteCharacter",
  {
    args: { stem: Schema.String, name: Schema.String },
    success: DiscoverMessage,
    invalidates: () => [CharactersTag],
  },
) {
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

/** Structured text fields extracted from a character card's V2 `data`. */
export interface CardDetails {
  readonly description: string;
  readonly personality: string;
  readonly scenario: string;
  readonly firstMes: string;
  readonly creatorNotes: string;
  readonly creator: string;
  readonly version: string;
}

const cardRank = (seed: number, stem: string): number => {
  let hash = (seed ^ 0x811c9dc5) >>> 0;
  for (let index = 0; index < stem.length; index += 1) {
    hash ^= stem.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  hash ^= hash >>> 16;
  hash = Math.imul(hash, 0x85ebca6b) >>> 0;
  hash ^= hash >>> 13;
  hash = Math.imul(hash, 0xc2b2ae35) >>> 0;
  return (hash ^ (hash >>> 16)) >>> 0;
};

/**
 * Returns a deterministic shuffled deck for `filter` and `seed` where each
 * card's rank depends only on `(seed, stem)`, so removing a card preserves
 * the relative order of every remaining card.
 */
export const buildDeck = (
  characters: ReadonlyArray<Characters_Entry>,
  recent: ReadonlyArray<Chats_RecentChat>,
  filter: DeckFilter,
  seed: number,
  excluded: ReadonlySet<string> = new Set(),
): ReadonlyArray<Characters_Entry> => {
  const chatted = new Set(recent.map((chat) => chat.card));
  const pool = characters.filter((character) => {
    if (excluded.has(character.stem)) return false;
    if (filter === "unchatted") return !chatted.has(character.stem);
    if (filter === "favourites") return character.fav;
    return true;
  });
  return [...pool].sort(
    (a, b) => cardRank(seed, a.stem) - cardRank(seed, b.stem) || a.stem.localeCompare(b.stem),
  );
};

/**
 * Keeps the first `pinCount` queued cards untouched (so the visible card and
 * peek card never flicker) while replacing or extending the tail with newly
 * ranked server results.
 */
export const mergeQueueTail = (
  current: ReadonlyArray<QueueItem>,
  incoming: ReadonlyArray<QueueItem>,
  excluded: ReadonlySet<string>,
  pinCount = 2,
): ReadonlyArray<QueueItem> => {
  const pinned = current.filter((item) => !excluded.has(item.stem)).slice(0, pinCount);
  const seen = new Set(pinned.map((item) => item.stem));
  const tail: Array<QueueItem> = [];
  for (const item of incoming) {
    if (excluded.has(item.stem) || seen.has(item.stem)) continue;
    seen.add(item.stem);
    tail.push(item);
  }
  return [...pinned, ...tail];
};

/** Resolves the ordered Discover cards from the server queue or local shuffle fallback. */
export const resolvedDeck = (
  characters: AsyncResult.AsyncResult<ReadonlyArray<Characters_Entry>, string>,
  recent: AsyncResult.AsyncResult<ReadonlyArray<Chats_RecentChat>, string>,
  state: {
    readonly filter: DeckFilter;
    readonly seed: number;
    readonly queue: ReadonlyArray<QueueItem>;
    readonly deckLoaded: boolean;
    readonly deckTotal: number;
    readonly passed: ReadonlyArray<PassedEntry>;
    readonly deleted: ReadonlyArray<string>;
  },
) => {
  const list = AsyncResult.getOrElse(characters, () => []);
  const byStem = new Map(list.map((card) => [card.stem, card]));
  const excluded = new Set([...state.deleted, ...state.passed.map((entry) => entry.stem)]);

  if (state.deckLoaded) {
    const items: Array<{ readonly card: Characters_Entry; readonly meta: QueueItem }> = [];
    for (const meta of state.queue) {
      if (excluded.has(meta.stem)) continue;
      const card = byStem.get(meta.stem);
      if (card !== undefined) items.push({ card, meta });
    }
    return {
      total: state.deckTotal,
      remainingCount: Math.max(items.length, state.deckTotal - excluded.size),
      items,
    };
  }

  const chats = AsyncResult.getOrElse(recent, () => []);
  const full = buildDeck(list, chats, state.filter, state.seed, new Set(state.deleted));
  const items = full
    .filter((card) => !excluded.has(card.stem))
    .map((card) => ({
      card,
      meta: { stem: card.stem, score: 0, reason: "", ai_tags: [], summary: "" } as QueueItem,
    }));
  return { total: full.length, remainingCount: items.length, items };
};

/** Classifies a pointer drag delta into pass (left), chat (right), favourite (up), or none. */
export const classifySwipe = (
  dx: number,
  dy: number,
  allowUp: boolean,
  threshold = 90,
): SwipeOutcome => {
  const absX = Math.abs(dx);
  const absY = Math.abs(dy);
  if (absX >= threshold && absX >= absY * 1.15) return dx < 0 ? "pass" : "chat";
  if (allowUp && dy <= -threshold && absY >= absX * 1.2) return "fav";
  return null;
};

/** Computes the active preview badge and normalized intensity (0..1) while dragging. */
export const dragPreview = (
  dx: number,
  dy: number,
  allowUp: boolean,
  threshold = 90,
): { readonly outcome: SwipeOutcome; readonly strength: number } => {
  const absX = Math.abs(dx);
  const absY = Math.abs(dy);
  if (absX > 18 && absX >= absY * 1.1) {
    return { outcome: dx < 0 ? "pass" : "chat", strength: Math.min(1, absX / threshold) };
  }
  if (allowUp && dy < -18 && absY >= absX * 1.1) {
    return { outcome: "fav", strength: Math.min(1, absY / threshold) };
  }
  return { outcome: null, strength: 0 };
};

const stringField = (data: CardData | undefined, key: string): string => {
  const value = data?.[key];
  return typeof value === "string" ? value.trim() : "";
};

/** Reads human-readable story and metadata fields out of V2 `CardData`. */
export const cardFields = (data: CardData | undefined): CardDetails => ({
  description: stringField(data, "description"),
  personality: stringField(data, "personality"),
  scenario: stringField(data, "scenario"),
  firstMes: stringField(data, "first_mes"),
  creatorNotes: stringField(data, "creator_notes"),
  creator: stringField(data, "creator"),
  version: stringField(data, "character_version"),
});

/** Removes a character from a list of passed stems so deleted cards cannot be undone back. */
export const withoutStem = (stems: ReadonlyArray<string>, stem: string): ReadonlyArray<string> =>
  stems.filter((item) => item !== stem);

/** Computes the active card's CSS transform and opacity during rest, drag, or swipe exit. */
export const cardMotionStyle = (
  drag: DragState,
  exiting: SwipeExit | null,
): Record<string, string> => {
  if (exiting !== null) {
    if (exiting.outcome === "pass") {
      return { transform: "translate3d(-125%, 24px, 0) rotate(-18deg)", opacity: "0" };
    }
    if (exiting.outcome === "chat") {
      return { transform: "translate3d(125%, 24px, 0) rotate(18deg)", opacity: "0" };
    }
    return { transform: "translate3d(0, -120%, 0) scale(0.95)", opacity: "0" };
  }
  if (!drag.active) {
    return { transform: "translate3d(0px, 0px, 0) rotate(0deg)", opacity: "1" };
  }
  const x = drag.allowUp ? drag.dx * 0.2 : drag.dx;
  const y = drag.allowUp ? Math.min(0, drag.dy) : drag.dy * 0.14;
  const angle = drag.allowUp ? 0 : Math.max(-16, Math.min(16, drag.dx * 0.045));
  return {
    transform: `translate3d(${x.toFixed(1)}px, ${y.toFixed(1)}px, 0) rotate(${angle.toFixed(2)}deg)`,
    opacity: "1",
  };
};

/** Formats an estimated USD amount into a compact readable string. */
export const formatUsd = (amount: number): string => {
  if (amount <= 0) return "$0.00";
  if (amount < 0.01) return "<$0.01";
  return `$${amount.toFixed(2)}`;
};
