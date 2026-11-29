import { Component, Subscription, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Layer, Schema, Stream } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Square } from "lucide";
import type { Speech_Settings } from "../../../../api/generated.ts";
import { Taverne } from "../../../../api/Taverne.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import { ReadSpeech } from "../../../../queries/settings/ReadSpeech.ts";
import { narrate, read, voiceFor } from "./narrate.ts";
import { ListVoices, reading, type Said, Speaker } from "./Speaker.ts";

const NarratorMessage = UiSchema.TaggedEnum({
  StartedReading: { token: Schema.String },
  ClickedSilence: {},
  FinishedReading: {},
});

/**
 * A reply the chat has just finished, named by the revision it was saved as,
 * which is what tells one reply from the next.
 */
export const Arrived = Schema.Struct({
  text: Schema.String,
  name: Schema.String,
  token: Schema.String,
});
export type Arrived = typeof Arrived.Type;

const NarratorDef = Html.component({
  name: "Narrator",
  props: Schema.Struct({ arrived: Schema.NullOr(Arrived) }),
  model: Schema.Struct({
    /** The token of the reply being read aloud, or nothing while none is. */
    reading: Schema.String,
    /** The token of the reply the user stopped, so that it is not started again. */
    silenced: Schema.String,
  }),
  message: NarratorMessage,
  queries: {
    speech: { query: ReadSpeech, args: () => ({}) },
    browser: { query: ListVoices, args: () => ({}) },
  },
});

const orUndefined = <A, E>(result: AsyncResult.AsyncResult<A, E>): A | undefined =>
  AsyncResult.getOrElse(result, () => undefined);

interface State {
  readonly props: { readonly arrived: Arrived | null };
  readonly model: { readonly silenced: string };
  readonly queries: {
    readonly speech: AsyncResult.AsyncResult<Speech_Settings, string>;
    readonly browser: AsyncResult.AsyncResult<{ readonly speaks: boolean }, string>;
  };
}

/**
 * What the arriving reply is to be read as, or `undefined` where nothing is to
 * be read: speech switched off, `auto_generation` off, a voice of `disabled`, a
 * reply the user stopped, or no speech in this browser at all.
 */
const voiceOver = ($: State): Said | undefined => {
  const arrived = $.props.arrived;
  if (arrived === null || arrived.token === $.model.silenced) return undefined;
  if (orUndefined($.queries.browser)?.speaks !== true) return undefined;
  const speech = read(orUndefined($.queries.speech));
  if (!speech.enabled || !speech.autoGeneration) return undefined;
  const voice = voiceFor(speech.voiceMap, arrived.name);
  if (voice.kind === "silent") return undefined;
  const text = narrate(arrived.text, speech);
  return text === ""
    ? undefined
    : {
        text,
        voice: voice.kind === "voice" ? voice.name : undefined,
        rate: speech.rate,
        pitch: speech.pitch,
      };
};

const view = NarratorDef.view((h, model) =>
  h.button
    .class(
      cn(
        "flex size-10 shrink-0 items-center justify-center rounded-xl text-primary transition-colors hover:bg-accent",
        model.reading === "" && "hidden",
      ),
    )
    .attrs({ type: "button", "aria-label": "Stop speaking", title: "Stop speaking" })
    .on("click", NarratorMessage.ClickedSilence())
    .children(Icon(h, Square, "size-4 fill-current")),
);

/**
 * Reads each reply aloud as it arrives, while `auto_generation` is on, and
 * shows a button that stops it while it reads.
 */
export const NarratorNoDeps = NarratorDef.make({
  init: () => ({ reading: "", silenced: "" }),
  update: {
    StartedReading: ($, { token }) => $.evolve({ reading: token }),
    ClickedSilence: ($) =>
      $.evolve({ reading: "", silenced: $.props.arrived?.token ?? $.model.silenced }),
    FinishedReading: ($) => $.evolve({ reading: "" }),
  },
  subscriptions: ($) => {
    const spoken = voiceOver($);
    const token = $.props.arrived?.token ?? "";
    return [
      spoken !== undefined &&
        Subscription.make("narrate", token, () =>
          Stream.make(NarratorMessage.StartedReading({ token })).pipe(
            Stream.concat(reading(spoken, NarratorMessage.FinishedReading())),
          ),
        ),
    ];
  },
  view,
});

export const Narrator = NarratorNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ReadSpeech.layer, ListVoices.layer, Speaker.layer).pipe(
      Layer.provide(Layer.mergeAll(Taverne.layer(), Speaker.layer)),
    ),
  ),
);

/**
 * The reply a page has finished, for auto narration to read: `null` while one
 * is still arriving, which also stops the narration of the one before it.
 *
 * It does not go back to `null` when the page reads the reply back, because
 * that would end the narration a moment after it started.
 */
export const arrived = (
  reply: {
    readonly streamed: { readonly name: string; readonly mes: string };
    readonly revision: string | null;
  } | null,
): Arrived | null =>
  reply === null || reply.revision === null
    ? null
    : { text: reply.streamed.mes, name: reply.streamed.name, token: reply.revision };

/** The auto narrator and its stop button, as the composer places it. */
export const AutoNarration = <M>(h: Html.H<M>, arrived: Arrived | null) =>
  Narrator(h, { props: { arrived } });
