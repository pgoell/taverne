import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { Languages } from "lucide";
import { Taverne, withReason } from "../../../../api/Taverne.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import { ChatsTag } from "../../../../queries/tags.ts";

const TranslateActionMessage = UiSchema.TaggedEnum({
  ClickedTranslate: {},
  ChangedTranslation: {},
  FailedTranslation: { reason: Schema.String },
});

const TranslateActionEvents = UiSchema.TaggedEnum({
  Failed: { reason: Schema.String },
});

const Where = {
  card: Schema.String,
  chat: Schema.String,
  revision: Schema.String,
  index: Schema.Number,
};

const changed = <A, E, R>(call: Effect.Effect<A, E, R>) =>
  withReason(call).pipe(
    Effect.match({
      onSuccess: () => TranslateActionMessage.ChangedTranslation(),
      onFailure: (reason) => TranslateActionMessage.FailedTranslation({ reason }),
    }),
  );

class TranslateMessage extends Command.Service<TranslateMessage>()("translate/TranslateMessage", {
  args: Where,
  success: TranslateActionMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, revision, index }) =>
        changed(
          taverne.translateMessage(card, chat, index, { payload: { revision, auto: false } }),
        );
    }),
  );
}

class ClearTranslation extends Command.Service<ClearTranslation>()("translate/ClearTranslation", {
  args: Where,
  success: TranslateActionMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, revision, index }) =>
        changed(taverne.clearMessageTranslation(card, chat, index, { params: { revision } }));
    }),
  );
}

const TranslateActionProps = Schema.Struct({
  ...Where,
  /** Whether the message already shows a translation. */
  translated: Schema.Boolean,
});

const TranslateActionDef = Html.component({
  name: "TranslateAction",
  props: TranslateActionProps,
  model: Schema.Struct({ busy: Schema.Boolean }),
  message: TranslateActionMessage,
  events: TranslateActionEvents,
  restore: () => ({ busy: false }),
});

/**
 * The look of the other actions in a message's toolbar. It is written here
 * rather than taken from `Controls.ts`, which declares this component, so the
 * two files do not import each other.
 */
const action = cn(
  "flex size-8 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:pointer-events-none disabled:opacity-40",
);

const view = TranslateActionDef.fragment((h, model: { readonly busy: boolean }) => {
  const label = model.busy
    ? "Translating…"
    : h.props.translated
      ? "Show the original"
      : "Translate";
  return h.button
    .class(cn(action, h.props.translated && "text-primary"))
    .attrs({ type: "button", "aria-label": label, title: label })
    .attr("aria-pressed", h.props.translated ? "true" : "false")
    .disabled(model.busy)
    .on("click", TranslateActionMessage.ClickedTranslate())
    .children(Icon(h, Languages, cn("size-4", model.busy && "animate-pulse")));
});

/**
 * The action that translates one message, or takes its translation out again,
 * as SillyTavern's message translate button does.
 */
export const TranslateActionNoDeps = TranslateActionDef.make({
  init: () => ({ busy: false }),
  update: {
    ClickedTranslate: ($) => {
      if ($.model.busy) return $.model;
      const where = {
        card: $.props.card,
        chat: $.props.chat,
        revision: $.props.revision,
        index: $.props.index,
      };
      return $.evolve({ busy: true }).run(
        $.props.translated ? ClearTranslation.make(where) : TranslateMessage.make(where),
      );
    },
    ChangedTranslation: ($) => $.evolve({ busy: false }),
    FailedTranslation: ($, { reason }) =>
      $.evolve({ busy: false }).emit(TranslateActionEvents.Failed({ reason })),
  },
  view,
});

export const TranslateAction = TranslateActionNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(TranslateMessage.layer, ClearTranslation.layer).pipe(
      Layer.provide(Taverne.layer()),
    ),
  ),
);
