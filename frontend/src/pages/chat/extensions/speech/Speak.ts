import { Component, Subscription, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Layer, Schema } from "effect";
import { Square, Volume2 } from "lucide";
import { Taverne } from "../../../../api/Taverne.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import { iconButton } from "../../../../components/ui/Panel.ts";
import { ReadSpeech } from "../../../../queries/settings/ReadSpeech.ts";
import { orUndefined } from "../../../../queries/tags.ts";
import type { Message } from "../../messages/Message.ts";
import { narrate, OPENAI, read, type Speech, spokenText, voiceFor } from "./narrate.ts";
import { ListVoices, reading, type Said, Speaker } from "./Speaker.ts";

const SpeakMessage = UiSchema.TaggedEnum({
  ClickedSpeak: {},
  ClickedSilence: {},
  FinishedSpeaking: {},
  FailedSpeaking: { reason: Schema.String },
});

const SpeakEvents = UiSchema.TaggedEnum({ Failed: { reason: Schema.String } });

/** The message this action reads, as the chat holds it. */
const Spoken = Schema.Struct({
  mes: Schema.String,
  /** What another extension wrote over it, such as a translation. */
  display: Schema.NullOr(Schema.String),
  name: Schema.String,
  user: Schema.Boolean,
});
type Spoken = typeof Spoken.Type;

const SpeakDef = Html.component({
  name: "Speak",
  props: Spoken,
  model: Schema.Struct({
    /** How often the button was pressed, which keys the reading so a second press starts over. */
    asked: Schema.Number,
    reading: Schema.Boolean,
  }),
  message: SpeakMessage,
  events: SpeakEvents,
  queries: {
    speech: { query: ReadSpeech, args: () => ({}) },
    browser: { query: ListVoices, args: () => ({}) },
  },
});

/**
 * What reading this message aloud would say, and in which voice. It is
 * `undefined` where nothing is offered: speech switched off, no speech in this
 * browser, a voice map that keeps the speaker quiet, the user's own message
 * while those are not read, or shaping that leaves nothing to read.
 */
const voiceOver = (props: Spoken, speech: Speech, speaks: boolean): Said | undefined => {
  const server = speech.provider === OPENAI;
  if ((!speaks && !server) || !speech.enabled) return undefined;
  if (props.user && !speech.narrateUser) return undefined;
  const voice = voiceFor(server ? speech.openai.voiceMap : speech.voiceMap, props.name);
  if (voice.kind === "silent") return undefined;
  const text = narrate(spokenText(props.mes, props.display, speech), speech);
  return text === ""
    ? undefined
    : {
        text,
        voice: voice.kind === "voice" ? voice.name : server ? speech.openai.voice : undefined,
        rate: speech.rate,
        pitch: speech.pitch,
        server,
      };
};

const view = SpeakDef.view((h, model) => {
  const spoken = voiceOver(
    h.props,
    read(orUndefined(h.queries.speech)),
    orUndefined(h.queries.browser)?.speaks === true,
  );
  const stop = model.reading;
  return h.button
    .class(cn(iconButton, spoken === undefined && "hidden", stop && "text-primary"))
    .attrs({
      type: "button",
      "aria-label": stop ? "Stop speaking" : "Speak",
      title: stop ? "Stop speaking" : "Read this message aloud",
      "aria-pressed": stop ? "true" : "false",
    })
    .disabled(spoken === undefined)
    .on("click", stop ? SpeakMessage.ClickedSilence() : SpeakMessage.ClickedSpeak())
    .children(Icon(h, stop ? Square : Volume2, "size-4"));
});

/**
 * The Speak action on one message: the browser reads the message aloud, shaped
 * as the speech settings ask, and stops at a second press.
 */
export const SpeakNoDeps = SpeakDef.make({
  init: () => ({ asked: 0, reading: false }),
  update: {
    ClickedSpeak: ($) => $.evolve({ asked: (asked) => asked + 1, reading: true }),
    ClickedSilence: ($) => $.evolve({ reading: false }),
    FinishedSpeaking: ($) => $.evolve({ reading: false }),
    FailedSpeaking: ($, { reason }) =>
      $.evolve({ reading: false }).emit(SpeakEvents.Failed({ reason })),
  },
  subscriptions: ($) => {
    const spoken = $.model.reading
      ? voiceOver(
          $.props,
          read(orUndefined($.queries.speech)),
          orUndefined($.queries.browser)?.speaks === true,
        )
      : undefined;
    return [
      spoken !== undefined &&
        Subscription.make("speak", $.model.asked, () =>
          reading([spoken], SpeakMessage.FinishedSpeaking(), (reason) =>
            SpeakMessage.FailedSpeaking({ reason }),
          ),
        ),
    ];
  },
  view,
});

export const Speak = SpeakNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ReadSpeech.layer, ListVoices.layer, Speaker.layer).pipe(
      Layer.provide(Layer.mergeAll(Taverne.layer(), Speaker.layer)),
    ),
  ),
);

/** The Speak action on one message, as the message toolbar places it. */
export const SpeakAction = <M>(
  h: Html.H<M>,
  key: string,
  message: Message,
  failed: (reason: string) => M,
) =>
  Speak(h, {
    key,
    props: {
      mes: message.mes,
      display: message.extra?.display_text ?? null,
      name: message.name,
      user: message.is_user === true,
    },
    onEmit: { Failed: ({ reason }) => failed(reason) },
  });
