import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Quick_replies_Shown } from "../../../../api/generated.ts";
import { Taverne, withReason } from "../../../../api/Taverne.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { Note } from "../../../../components/ui/Panel.ts";
import { ListQuickReplySets } from "../../../../queries/extensions/quickReplies/ListSets.ts";
import {
  ReadCharacterQuickReplies,
  ReadChatQuickReplies,
} from "../../../../queries/extensions/quickReplies/ReadPicked.ts";
import { QuickRepliesTag, SettingsTag } from "../../../../queries/tags.ts";
import { SetPicker } from "../../../settings/quickReplies/Picker.ts";
import {
  type Listed,
  movedSet,
  shownSet,
  withoutSet,
  withSet,
} from "../../../settings/quickReplies/sets.ts";

const Which = Schema.Literals(["character", "chat"]);
type Which = typeof Which.Type;

const Place = Schema.Literals([-1, 1]);

const ChatSetsMessage = UiSchema.TaggedEnum({
  AddedSet: { which: Which, set: Schema.String },
  RemovedSet: { which: Which, at: Schema.Number },
  MovedSet: { which: Which, at: Schema.Number, by: Place },
  ShownSet: { which: Which, at: Schema.Number, visible: Schema.Boolean },
  SucceededChange: {},
  FailedChange: { reason: Schema.String },
});
type ChatSetsMessage = typeof ChatSetsMessage.Type;

const changed = <A, E, R>(call: Effect.Effect<A, E, R>) =>
  withReason(call).pipe(
    Effect.match({
      onSuccess: () => ChatSetsMessage.SucceededChange(),
      onFailure: (reason) => ChatSetsMessage.FailedChange({ reason }),
    }),
  );

class PickSets extends Command.Service<PickSets>()("chat/PickQuickReplySets", {
  args: {
    card: Schema.String,
    chat: Schema.optional(Schema.String),
    which: Which,
    sets: Schema.Array(Quick_replies_Shown),
  },
  success: ChatSetsMessage,
  invalidates: () => [QuickRepliesTag, SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, which, sets }) => {
        if (which === "character") {
          return changed(taverne.pickCharacterQuickReplies(card, { payload: { sets } }));
        }
        return chat === undefined
          ? Effect.succeed(ChatSetsMessage.SucceededChange())
          : changed(taverne.pickChatQuickReplies(card, chat, { payload: { sets } }));
      };
    }),
  );
}

const ChatSetsModel = Schema.Struct({ error: Schema.String });
type ChatSetsModel = typeof ChatSetsModel.Type;

const ChatSetsDef = Html.component({
  name: "ChatQuickReplySets",
  props: Schema.Struct({ card: Schema.String, chat: Schema.optional(Schema.String) }),
  model: ChatSetsModel,
  message: ChatSetsMessage,
  queries: {
    names: { query: ListQuickReplySets, args: () => ({}) },
    character: { query: ReadCharacterQuickReplies, args: ({ props }) => ({ card: props.card }) },
    chat: {
      query: ReadChatQuickReplies,
      args: ({ props }) =>
        props.chat === undefined ? undefined : { card: props.card, chat: props.chat },
    },
  },
});

type Picked = { readonly sets: ReadonlyArray<Quick_replies_Shown> };

type State = {
  readonly props: { readonly card: string; readonly chat?: string | undefined };
  readonly queries: {
    readonly character: AsyncResult.AsyncResult<Picked, unknown>;
    readonly chat: AsyncResult.AsyncResult<Picked, unknown>;
  };
};

const none: Listed = [];

const listOf = ($: State, which: Which): Listed =>
  AsyncResult.getOrElse(
    which === "character" ? $.queries.character : $.queries.chat,
    () => undefined,
  )?.sets ?? none;

/** The command that writes one of the two lists back, with `change` applied. */
const sending = ($: State, which: Which, change: (list: Listed) => Listed) =>
  PickSets.make({
    card: $.props.card,
    ...($.props.chat === undefined ? {} : { chat: $.props.chat }),
    which,
    sets: change(listOf($, which)),
  });

type H = Html.H<ChatSetsMessage>;

const picks = (which: Which) => ({
  add: (set: string) => ChatSetsMessage.AddedSet({ which, set }),
  remove: (at: number) => ChatSetsMessage.RemovedSet({ which, at }),
  move: (at: number, by: -1 | 1) => ChatSetsMessage.MovedSet({ which, at, by }),
  shown: (at: number, visible: boolean) => ChatSetsMessage.ShownSet({ which, at, visible }),
});

const Group = (h: H, title: string, list: Listed, names: ReadonlyArray<string>, which: Which) =>
  h.div.class(cn("flex flex-col gap-2")).children(
    h.h3.class(cn("text-sm font-semibold")).children(title),
    SetPicker(h, {
      list,
      names,
      empty: which === "character" ? "None for this character." : "None for this chat.",
      picks: picks(which),
    }),
  );

const view = ChatSetsDef.fragment((h, model: ChatSetsModel) => {
  const names = AsyncResult.getOrElse(h.queries.names, () => undefined)?.names ?? [];
  return h.div
    .class(cn("flex flex-col gap-4 border-t border-border pt-4"))
    .children(
      h.h2.class(cn("font-serif text-lg")).children("Quick Replies"),
      Note(h, model.error, "error"),
      Group(h, "This character", listOf(h, "character"), names, "character"),
      h.props.chat !== undefined && Group(h, "This chat", listOf(h, "chat"), names, "chat"),
    );
});

/** The set lists this character and this chat add, as the chat's panel shows them. */
export const ChatQuickReplySetsNoDeps = ChatSetsDef.make({
  init: () => ({ error: "" }),
  update: {
    AddedSet: ($, { which, set }) =>
      $.evolve({ error: "" }).run(sending($, which, (list) => withSet(list, set))),
    RemovedSet: ($, { which, at }) =>
      $.evolve({ error: "" }).run(sending($, which, (list) => withoutSet(list, at))),
    MovedSet: ($, { which, at, by }) =>
      $.evolve({ error: "" }).run(sending($, which, (list) => movedSet(list, at, by))),
    ShownSet: ($, { which, at, visible }) =>
      $.evolve({ error: "" }).run(sending($, which, (list) => shownSet(list, at, visible))),
    SucceededChange: ($) => $.evolve({ error: "" }),
    FailedChange: ($, { reason }) => $.evolve({ error: reason }),
  },
  view,
});

export const ChatQuickReplySets = ChatQuickReplySetsNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ListQuickReplySets.layer,
      ReadCharacterQuickReplies.layer,
      ReadChatQuickReplies.layer,
      PickSets.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
