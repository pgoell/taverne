import { Component, Subscription, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Mic, MicOff } from "lucide";
import { cn } from "../../../../components/ui/cn.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import { grown } from "./narrate.ts";
import { ListVoices, listening, Speaker } from "./Speaker.ts";

const DictationMessage = UiSchema.TaggedEnum({
  ClickedMicrophone: {},
  Heard: { text: Schema.String, settled: Schema.Boolean },
  EndedHearing: {},
});
type DictationMessage = typeof DictationMessage.Type;

/** What the microphone adds to the draft, as the whole draft the composer shows. */
const DictationEvents = UiSchema.TaggedEnum({ Dictated: { draft: Schema.String } });

const DictationDef = Html.component({
  name: "Dictation",
  props: Schema.Struct({ draft: Schema.String }),
  model: Schema.Struct({
    listening: Schema.Boolean,
    /** How often the microphone was switched on, which keys each turn of listening. */
    turns: Schema.Number,
    /** The words the browser has not settled on yet, which the button shows. */
    hearing: Schema.String,
  }),
  message: DictationMessage,
  events: DictationEvents,
  queries: { browser: { query: ListVoices, args: () => ({}) } },
});

const orUndefined = <A, E>(result: AsyncResult.AsyncResult<A, E>): A | undefined =>
  AsyncResult.getOrElse(result, () => undefined);

const view = DictationDef.view((h, model) => {
  const listens = orUndefined(h.queries.browser)?.listens === true;
  const on = model.listening;
  return h.button
    .class(
      cn(
        "flex size-10 shrink-0 items-center justify-center rounded-xl transition-colors",
        !listens && "hidden",
        on
          ? "animate-pulse bg-primary/20 text-primary"
          : "text-muted-foreground hover:bg-accent hover:text-foreground",
      ),
    )
    .attrs({
      type: "button",
      "aria-label": on ? "Stop dictating" : "Dictate",
      "aria-pressed": on ? "true" : "false",
      title: on ? (model.hearing === "" ? "Listening…" : model.hearing) : "Dictate your message",
    })
    .disabled(!listens)
    .on("click", DictationMessage.ClickedMicrophone())
    .children(Icon(h, on ? MicOff : Mic, "size-4"));
});

/**
 * The microphone in the composer: while it is on, what the browser settles on
 * hearing is written to the end of the draft.
 */
export const DictationNoDeps = DictationDef.make({
  init: () => ({ listening: false, turns: 0, hearing: "" }),
  update: {
    ClickedMicrophone: ($) =>
      $.evolve({
        listening: (on) => !on,
        turns: (turns) => turns + 1,
        hearing: "",
      }),
    Heard: ($, { text, settled }) =>
      settled
        ? $.evolve({ hearing: "" }).emit(
            DictationEvents.Dictated({ draft: grown($.props.draft, text) }),
          )
        : $.evolve({ hearing: text }),
    EndedHearing: ($) => $.evolve({ listening: false, hearing: "" }),
  },
  subscriptions: ($) => [
    $.model.listening &&
      Subscription.make("hear", $.model.turns, () =>
        listening<DictationMessage>(
          ({ text, settled }) => DictationMessage.Heard({ text, settled }),
          DictationMessage.EndedHearing(),
        ),
      ),
  ],
  view,
});

export const Dictation = DictationNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ListVoices.layer, Speaker.layer).pipe(Layer.provide(Speaker.layer)),
  ),
);

/** The microphone button, as the composer places it beside the draft. */
export const Microphone = <M>(h: Html.H<M>, draft: string, dictated: (draft: string) => M) =>
  Dictation(h, {
    props: { draft },
    onEmit: { Dictated: ({ draft }) => dictated(draft) },
  });
