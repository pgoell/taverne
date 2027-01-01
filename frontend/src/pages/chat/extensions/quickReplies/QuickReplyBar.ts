import { Command, Component, Subscription, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema, Stream } from "effect";
import { AsyncResult } from "effect/reactivity";
import { X, Zap } from "lucide";
import type { Quick_replies_Shown } from "../../../../api/generated.ts";
import { Taverne } from "../../../../api/Taverne.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import {
  ReadCharacterQuickReplies,
  ReadChatQuickReplies,
} from "../../../../queries/extensions/quickReplies/ReadPicked.ts";
import { ReadQuickReplySet } from "../../../../queries/extensions/quickReplies/ReadSet.ts";
import { ReadQuickReplySettings } from "../../../../queries/extensions/quickReplies/ReadSettings.ts";
import {
  type QuickReplySet,
  type Reply,
  TRANSPARENT,
} from "../../../../queries/extensions/quickReplies/Set.ts";
import { NEEDS_A_CARD } from "../../script/composing.ts";
import { ScriptRun } from "../../script/ScriptRun.ts";
import {
  failed,
  finished,
  inkOf,
  labelOf,
  openedChat,
  pressOf,
  QuickReplyBarMessage,
  type Row,
  Run,
  rowsOf,
  STARTED,
  shownOf,
  textOf,
  titleOf,
  wrote,
} from "./bar.ts";

/**
 * Tells the server that this chat is open, which runs the quick replies of
 * `executeOnChatChange` and, on the first chat any client opens, those of
 * `executeOnStartup`. What one of them writes lands in the chat file, and the
 * change feed has the page read it again; most opens run nothing, so the page
 * does not read the whole chat a second time on its own.
 */
class TellOpened extends Command.Service<TellOpened>()("quickReplies/TellOpened", {
  args: { card: Schema.String, chat: Schema.String },
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat }: { readonly card: string; readonly chat: string }) =>
        Effect.ignore(taverne.chatOpened(card, chat, undefined));
    }),
  );
}

const QuickReplyBarEvents = UiSchema.TaggedEnum({
  Pressed: { text: Schema.String },
  RequestedSend: {},
});

const QuickReplyBarModel = Schema.Struct({
  run: Schema.NullOr(Run),
  /** The script a press started, which `runs` keys so each press runs its own. */
  script: Schema.NullOr(Schema.String),
  runs: Schema.Number,
});
type QuickReplyBarModel = typeof QuickReplyBarModel.Type;

const none: ReadonlyArray<Quick_replies_Shown> = [];

type Picked = { readonly sets: ReadonlyArray<Quick_replies_Shown> };

type Lists = {
  readonly queries: {
    readonly settings: AsyncResult.AsyncResult<
      {
        readonly sets: ReadonlyArray<Quick_replies_Shown>;
        readonly switches: { readonly is_enabled: boolean; readonly is_combined: boolean };
      },
      unknown
    >;
    readonly character: AsyncResult.AsyncResult<Picked, unknown>;
    readonly chat: AsyncResult.AsyncResult<Picked, unknown>;
  };
};

const namesOf = ($: Lists): ReadonlyArray<string> =>
  shownOf({
    global: AsyncResult.getOrElse($.queries.settings, () => undefined)?.sets ?? none,
    chat: AsyncResult.getOrElse($.queries.chat, () => undefined)?.sets ?? none,
    character: AsyncResult.getOrElse($.queries.character, () => undefined)?.sets ?? none,
  });

const QuickReplyBarDef = Html.component({
  name: "QuickReplyBar",
  props: Schema.Struct({
    card: Schema.optional(Schema.String),
    chat: Schema.optional(Schema.String),
    draft: Schema.String,
  }),
  model: QuickReplyBarModel,
  message: QuickReplyBarMessage,
  events: QuickReplyBarEvents,
  queries: {
    settings: { query: ReadQuickReplySettings, args: () => ({}) },
    character: {
      query: ReadCharacterQuickReplies,
      args: ({ props }) => (props.card === undefined ? undefined : { card: props.card }),
    },
    chat: {
      query: ReadChatQuickReplies,
      args: ({ props }) =>
        props.card === undefined || props.chat === undefined
          ? undefined
          : { card: props.card, chat: props.chat },
    },
    sets: {
      queryMany: ReadQuickReplySet,
      args: ($) => namesOf($).map((name) => ({ name })),
    },
  },
});

type H = Html.H<QuickReplyBarMessage>;

const painted = (row: Row) => {
  if (row.color === TRANSPARENT) return {};
  if (row.onlyBorderColor) return { borderColor: row.color };
  const ink = inkOf(row.color);
  return { backgroundColor: row.color, borderColor: row.color, ...(ink && { color: ink }) };
};

const Button = (h: H, row: Row, reply: Reply, at: number) =>
  h.button
    .class(
      cn(
        "inline-flex h-10 shrink-0 items-center gap-1.5 rounded-full border border-border bg-muted px-3.5 text-sm text-foreground/90 transition-colors hover:bg-accent hover:text-foreground active:scale-[0.98] sm:h-8 sm:px-3 sm:text-xs",
      ),
    )
    .style(painted(row))
    .attrs({ type: "button", title: titleOf(reply) })
    .on("click", QuickReplyBarMessage.PressedReply({ set: row.set, message: reply.message }))
    .children(
      reply.icon !== null && Icon(h, Zap, "size-3.5 opacity-70"),
      h.span.class(cn("whitespace-nowrap")).children(labelOf(reply, row.set, at)),
    );

const bare = "[scrollbar-width:none] [&::-webkit-scrollbar]:hidden";

/** One set's line of buttons, which never wraps or grows. */
const Line = <M>(h: Html.H<M>) => h.div.class(cn("flex shrink-0 items-center gap-2 sm:flex-wrap"));

/** What a script run is saying, until the next run or a tap on its cross. */
const RunLine = (h: H, run: Run) => {
  const text = textOf(run);
  if (text === undefined) return false;
  return h.div
    .class(
      cn(
        "mx-2 mb-1.5 flex items-start gap-2 rounded-md border px-3 py-1.5 text-sm sm:mx-5",
        run.failed
          ? "border-destructive/30 bg-destructive/15 text-destructive"
          : "border-border bg-muted/60 text-foreground/80",
      ),
    )
    .attr("role", "status")
    .children(
      h.p.class(cn("min-w-0 flex-1 whitespace-pre-wrap break-words font-mono")).children(text),
      h.button
        .class(
          cn(
            "flex size-8 shrink-0 items-center justify-center rounded-md text-foreground/50 hover:bg-accent hover:text-foreground sm:size-6",
          ),
        )
        .attrs({ type: "button", title: "Dismiss" })
        .attr("aria-label", "Dismiss")
        .on("click", QuickReplyBarMessage.DismissedRun())
        .children(Icon(h, X, "size-3.5")),
    );
};

/**
 * The run a press started, which lasts as long as it is on screen: it shows
 * the dialogs `/input`, `/popup` and `/buttons` ask for and the toasts of
 * `/echo`, and tells the bar what to put in its line.
 */
const Started = (h: H, model: QuickReplyBarModel, card?: string, chat?: string) => {
  if (model.script === null || card === undefined || chat === undefined) return false;
  return ScriptRun(h, {
    key: `script-${model.runs}`,
    props: { card, chat, script: model.script },
    onEmit: {
      Wrote: ({ text }) => QuickReplyBarMessage.Wrote({ text }),
      Ended: ({ pipe }) => QuickReplyBarMessage.Finished({ pipe }),
      Failed: ({ reason }) =>
        reason === ""
          ? QuickReplyBarMessage.DismissedRun()
          : QuickReplyBarMessage.Failed({ reason }),
      RequestedDraft: ({ text }) => QuickReplyBarMessage.Composed({ text }),
    },
  });
};

/**
 * A phone gets every set in one scrolling strip, however many sets are shown,
 * because a line each would take the chat's height; a wide screen stacks them.
 */
const view = QuickReplyBarDef.fragment((h, model: QuickReplyBarModel) => {
  const switches = AsyncResult.getOrElse(h.queries.settings, () => undefined)?.switches;
  const found = new Map<string, QuickReplySet>();
  for (const { args, result } of h.queries.sets) {
    const set = AsyncResult.getOrElse(result, () => undefined);
    if (set !== undefined) found.set(args.name, set);
  }
  const rows = switches?.is_enabled === true ? rowsOf(namesOf(h), found) : [];
  const said = model.run === null ? false : RunLine(h, model.run);
  const started = Started(h, model, h.props.card, h.props.chat);
  if (rows.length === 0 && said === false) return h.div.class(cn("hidden")).children(started);
  const buttons = rows.map((row, line) =>
    row.replies.map((reply, at) => Button(h, row, reply, at).key(`${line}:${at}`)),
  );
  return h.div.class(cn("flex shrink-0 flex-col")).children(
    started,
    said,
    rows.length > 0 &&
      h.div
        .class(
          cn(
            "flex gap-4 overflow-x-auto px-2 pb-2 sm:flex-col sm:gap-1.5 sm:overflow-x-visible sm:px-5",
            bare,
          ),
        )
        .attr("aria-label", "Quick replies")
        .children(
          switches?.is_combined === true
            ? Line(h).children(...buttons.flat())
            : buttons.map((line, at) =>
                Line(h)
                  .key(String(at))
                  .children(...line),
              ),
        ),
  );
});

/** The quick reply buttons above the composer, from the sets this chat shows. */
export const QuickReplyBarNoDeps = QuickReplyBarDef.make({
  init: () => ({ run: null, script: null, runs: 0 }),
  update: {
    PressedReply: ($, { set, message }) => {
      const found = $.queries.sets.get({ name: set });
      const sent =
        found._tag === "Some"
          ? AsyncResult.getOrElse(found.value.result, () => undefined)
          : undefined;
      if (sent === undefined) return $.model;
      const press = pressOf(sent, message, $.props.draft);
      if (press.kind === "script") {
        if ($.props.card === undefined || $.props.chat === undefined)
          return $.evolve({ run: failed(STARTED, NEEDS_A_CARD) });
        return $.evolve({ run: STARTED, script: press.script, runs: (runs) => runs + 1 });
      }
      const pressed = QuickReplyBarEvents.Pressed({ text: press.text });
      return press.send ? $.emit(pressed, QuickReplyBarEvents.RequestedSend()) : $.emit(pressed);
    },
    Composed: ($, { text }) => $.emit(QuickReplyBarEvents.Pressed({ text })),
    Wrote: ($, { text }) => $.evolve({ run: wrote($.model.run ?? STARTED, text) }),
    Finished: ($, { pipe }) =>
      $.evolve({ run: finished($.model.run ?? STARTED, pipe), script: null }),
    Failed: ($, { reason }) =>
      $.evolve({ run: failed($.model.run ?? STARTED, reason), script: null }),
    DismissedRun: ($) => $.evolve({ run: null, script: null }),
    OpenedChat: ($) => {
      const open = openedChat($.props);
      return open === undefined
        ? $.model
        : $.run(TellOpened.make({ card: open.card, chat: open.chat }));
    },
  },
  subscriptions: ($) => {
    const open = openedChat($.props);
    return [
      open !== undefined &&
        Subscription.make("opened", open.key, () => Stream.make(QuickReplyBarMessage.OpenedChat())),
    ];
  },
  view,
});

export const QuickReplyBar = QuickReplyBarNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ReadQuickReplySettings.layer,
      ReadCharacterQuickReplies.layer,
      ReadChatQuickReplies.layer,
      ReadQuickReplySet.layer,
      TellOpened.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
