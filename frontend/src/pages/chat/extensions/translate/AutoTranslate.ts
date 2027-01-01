import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { Taverne, withReason } from "../../../../api/Taverne.ts";
import { ChatPageMessage } from "../../actions.ts";
import type { Controls, Shown } from "../../messages/controls/Controls.ts";

const AutoTranslateMessage = UiSchema.TaggedEnum({
  CompletedTranslateReply: {},
  FailedTranslateReply: { reason: Schema.String },
});

const AutoTranslateEvents = UiSchema.TaggedEnum({
  Failed: { reason: Schema.String },
});

const AutoTranslateProps = Schema.Struct({
  card: Schema.String,
  chat: Schema.String,
  revision: Schema.String,
  index: Schema.Number,
});

/**
 * Asks the server to translate the reply. The server translates it only when
 * `auto_mode` asks for one, so the setting is read in one place and every
 * device behaves the same. A translation it writes reaches the page through
 * the change feed; with `auto_mode` off it writes nothing, and the page has
 * no reason to read the chat again.
 */
class TranslateReply extends Command.Service<TranslateReply>()("translate/TranslateReply", {
  args: AutoTranslateProps,
  success: AutoTranslateMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, revision, index }) =>
        withReason(
          taverne.translateMessage(card, chat, index, { payload: { revision, auto: true } }),
        ).pipe(
          Effect.match({
            onSuccess: () => AutoTranslateMessage.CompletedTranslateReply(),
            onFailure: (reason) => AutoTranslateMessage.FailedTranslateReply({ reason }),
          }),
        );
    }),
  );
}

const TranslatingDef = Html.component({
  name: "Translating",
  props: AutoTranslateProps,
  model: Schema.Struct({}),
  message: AutoTranslateMessage,
  events: AutoTranslateEvents,
});

const view = TranslatingDef.fragment((h) =>
  h.span.attrs({ hidden: "", "data-translating": h.props.revision }),
);

const TranslatingNoDeps = TranslatingDef.make({
  init: ($) =>
    $.set({}).run(
      TranslateReply.make({
        card: $.props.card,
        chat: $.props.chat,
        revision: $.props.revision,
        index: $.props.index,
      }),
    ),
  update: {
    CompletedTranslateReply: ($) => $.model,
    FailedTranslateReply: ($, { reason }) =>
      $.set($.model).emit(AutoTranslateEvents.Failed({ reason })),
  },
  view,
});

const Translating = TranslatingNoDeps.pipe(
  Component.provide(Layer.provide(TranslateReply.layer, Taverne.layer())),
);

/**
 * Whether the chat's last message is one the server should be asked about: a
 * stored reply from the character which holds no translation yet. Nothing is
 * asked while a reply is still arriving, so a request cannot name a revision
 * that is about to change.
 */
export const asksForOne = (shown: ReadonlyArray<Shown>, controls: Controls) => {
  const last = shown[shown.length - 1];
  if (controls.busy || last === undefined || !last.stored) return undefined;
  const { message } = last;
  if (message.is_user === true || message.extra?.display_text !== undefined) return undefined;
  return last.index;
};

/**
 * Asks about a new reply once, and draws nothing.
 *
 * A fresh instance is mounted for each revision of the chat, which is how a
 * component acts on a change rather than on a new prop, so each reply is
 * asked about once.
 */
export const AutoTranslate = (
  h: Html.H<ChatPageMessage>,
  shown: ReadonlyArray<Shown>,
  controls: Controls,
) => {
  const open = controls.open;
  const index = asksForOne(shown, controls);
  if (open === null || index === undefined) return undefined;
  return Translating(h, {
    key: open.revision,
    props: { ...open, index },
    onEmit: { Failed: ({ reason }) => ChatPageMessage.FailedChange({ reason }) },
  });
};
