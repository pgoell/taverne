import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Predicate, Schema, Stream } from "effect";
import type { Script_Streamed } from "../../../api/generated.ts";
import { explain, Taverne } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { ToastProvider, ToastProviderMessage } from "../../../components/ui/Toasts.ts";
import { CharactersTag, ChatsTag, SettingsTag, WorldsTag } from "../../../queries/tags.ts";
import { Asked, answerOf, Closed, planOf, reasonOf } from "./effects.ts";

const ScriptRunMessage = UiSchema.TaggedEnum({
  ReceivedEffect: {
    command: Schema.String,
    data: Schema.Record(Schema.String, Schema.Json),
    answer: Schema.NullOr(Schema.Number),
  },
  ReceivedOutput: { text: Schema.String },
  EndedRun: { pipe: Schema.String },
  FailedRun: { reason: Schema.String, quiet: Schema.Boolean },
  UpdatedAnswer: { text: Schema.String },
  ClosedDialog: { closed: Closed },
  ToggledLabel: { label: Schema.String },
  ReceivedClipboard: { ticket: Schema.Number, text: Schema.String },
});
type ScriptRunMessage = typeof ScriptRunMessage.Type;

/** What the run tells whoever started it. */
export const ScriptRunEvents = UiSchema.TaggedEnum({
  /**
   * What a command wrote for the reader, such as the text `/genstream` streams.
   * A caller with nowhere to show it, as the composer has, lets it go by.
   */
  Wrote: { text: Schema.String },
  /** The run finished, with the value its last command left in the pipe. */
  Ended: { pipe: Schema.String },
  /** The run stopped, with the reason to show, which `/abort quiet=true` leaves empty. */
  Failed: { reason: Schema.String },
  /** `/setinput` asks for this text in the composer. */
  RequestedDraft: { text: Schema.String },
});

const toMessage = (data: Script_Streamed): ScriptRunMessage | undefined => {
  switch (data.type) {
    case "output":
      return ScriptRunMessage.ReceivedOutput({ text: data.text });
    case "effect":
      return ScriptRunMessage.ReceivedEffect({
        command: data.command,
        data: data.data,
        answer: data.answer ?? null,
      });
    case "done":
      return ScriptRunMessage.EndedRun({ pipe: data.pipe });
    case "error":
      return ScriptRunMessage.FailedRun({ reason: reasonOf(data), quiet: data.quiet });
    default:
      return undefined;
  }
};

const Chat = { card: Schema.String, chat: Schema.String };

/**
 * Runs the script and brings back what it does. The stream is the run: it is
 * interrupted when this component unmounts, which ends the run on the server,
 * a suspended effect included.
 */
class RunScript extends Command.Service<RunScript>()("script/RunScript", {
  args: { ...Chat, script: Schema.String },
  success: ScriptRunMessage,
  stream: true,
  invalidates: () => [ChatsTag, WorldsTag, SettingsTag, CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, script }) =>
        taverne.runScriptSse(card, chat, { payload: { script } }).pipe(
          Stream.map(({ data }) => toMessage(data)),
          Stream.filter(Predicate.isNotUndefined),
          Stream.catch((failure) =>
            Stream.fromEffect(
              Effect.map(explain(failure), (reason) =>
                ScriptRunMessage.FailedRun({ reason, quiet: false }),
              ),
            ),
          ),
        );
    }),
  );
}

/**
 * Hands the suspended run its answer. A ticket the run has moved past is
 * `not_found`, which is nothing the person has to hear about.
 */
class SendAnswer extends Command.Service<SendAnswer>()("script/SendAnswer", {
  args: { ...Chat, ticket: Schema.Number, value: Schema.String },
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, ticket, value }) =>
        Effect.ignore(taverne.answerScriptEffect(card, chat, ticket, { payload: { value } }));
    }),
  );
}

class WriteClipboard extends Command.Service<WriteClipboard>()("script/WriteClipboard", {
  args: { text: Schema.String },
}) {
  static readonly layer = this.toLayer(
    Effect.succeed(({ text }) =>
      Effect.ignore(Effect.tryPromise(() => navigator.clipboard.writeText(text))),
    ),
  );
}

class ReadClipboard extends Command.Service<ReadClipboard>()("script/ReadClipboard", {
  args: { ticket: Schema.Number },
  success: ScriptRunMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.succeed(({ ticket }) =>
      Effect.tryPromise(() => navigator.clipboard.readText()).pipe(
        Effect.orElseSucceed(() => ""),
        Effect.map((text) => ScriptRunMessage.ReceivedClipboard({ ticket, text })),
      ),
    ),
  );
}

const sending = (
  open: { readonly card: string; readonly chat: string },
  ticket: number,
  value: string,
) => SendAnswer.make({ card: open.card, chat: open.chat, ticket, value });

const ScriptRunModel = Schema.Struct({
  asked: Schema.NullOr(Asked),
  typed: Schema.String,
  toggled: Schema.Array(Schema.String),
  handles: Schema.Number,
  mobile: Schema.Boolean,
});
type ScriptRunModel = typeof ScriptRunModel.Type;

/** What `/is-mobile` asks about: a screen a finger drives. */
const phone = () =>
  typeof window !== "undefined" &&
  typeof window.matchMedia === "function" &&
  window.matchMedia("(pointer: coarse)").matches;

const button =
  "inline-flex min-h-11 items-center justify-center rounded-lg px-4 text-sm font-semibold transition-colors";

/** What a press of one of the dialog's buttons sends. */
const closing = (how: Closed["how"], label = "") =>
  ScriptRunMessage.ClosedDialog({ closed: { how, label } });

const Label = (h: Html.H<ScriptRunMessage>, asked: Asked, label: string, on: boolean) =>
  h.button
    .class(
      cn(
        button,
        "w-full border border-border bg-input text-foreground hover:border-primary/50 hover:bg-accent",
        on && "border-primary/60 bg-primary/20",
      ),
    )
    .attrs({
      type: "button",
      ...(asked.multiple ? { "aria-pressed": on ? "true" : "false" } : {}),
    })
    .on(
      "click",
      asked.multiple ? ScriptRunMessage.ToggledLabel({ label }) : closing("pressed", label),
    )
    .children(label);

const Foot = (h: Html.H<ScriptRunMessage>, asked: Asked) =>
  h.div.class(cn("mt-4 flex items-center justify-end gap-2")).children(
    (asked.shape !== "buttons" || asked.multiple) &&
      h.button
        .class(cn(button, "bg-primary text-primary-foreground hover:bg-primary/90"))
        .attr("type", "submit")
        .children(asked.ok),
    (asked.shape !== "popup" || asked.cancel !== null) &&
      h.button
        .class(cn(button, "text-muted-foreground hover:bg-accent hover:text-foreground"))
        .attr("type", "button")
        .on("click", closing("cancel"))
        .children(asked.cancel ?? "Cancel"),
  );

/** The dialog `/input`, `/popup` and `/buttons` ask through. */
const Dialog = (h: Html.H<ScriptRunMessage>, model: ScriptRunModel, asked: Asked) =>
  h.dialog
    .class(
      cn(
        "m-auto max-h-[85dvh] w-[calc(100%-1rem)] overflow-y-auto rounded-2xl border border-border bg-glass-strong p-4 text-foreground shadow-2xl backdrop-blur-xl backdrop-saturate-150 backdrop:bg-black/50 backdrop:backdrop-blur-sm sm:p-5",
        asked.large ? "max-w-2xl" : "max-w-md",
      ),
    )
    .attr("aria-label", "Script")
    .modal(true)
    .on("cancel", closing("dismissed"))
    .on("close", closing("dismissed"))
    .children(
      h.form.on("submit", closing("ok")).children(
        asked.question !== "" &&
          h.p
            .class(cn("font-serif text-lg break-words whitespace-pre-wrap"))
            .children(asked.question),
        asked.shape === "input" &&
          h.textarea
            .class(
              cn(
                "mt-3 w-full resize-none rounded-lg border border-border bg-input px-3 py-2 text-[15px] leading-6 outline-none focus:border-primary/50",
              ),
            )
            .attrs({ "aria-label": "Answer", rows: String(asked.rows), autofocus: "" })
            .value(model.typed)
            .on("input", ({ value }) => ScriptRunMessage.UpdatedAnswer({ text: value }))
            .on(
              "keydown",
              ({ key, shift, composing }) =>
                key === "Enter" && !shift && !composing && asked.rows === 1
                  ? closing("ok")
                  : undefined,
              { preventDefault: true },
            ),
        asked.shape === "buttons" &&
          h.div
            .class(cn("mt-3 flex flex-col gap-2"))
            .children(
              ...asked.labels.map((label) => Label(h, asked, label, model.toggled.includes(label))),
            ),
        Foot(h, asked),
      ),
    );

const ScriptRunDef = Html.component({
  name: "ScriptRun",
  props: Schema.Struct({ ...Chat, script: Schema.String }),
  model: ScriptRunModel,
  message: ScriptRunMessage,
  events: ScriptRunEvents,
  restore: false,
});

/**
 * One script run: it starts when this component mounts and ends when it
 * unmounts, and whoever mounted it hears the outcome through `events`.
 *
 * The run's `effect` events land here: `/echo` asks the `ToastProvider` for a
 * toast, `/input`, `/popup` and `/buttons` open the dialog and answer with
 * what was pressed, and a command this UI has no counterpart for is answered
 * with nothing rather than left waiting.
 */
export const ScriptRunNoDeps = ScriptRunDef.make({
  init: ($) =>
    $.set({ asked: null, typed: "", toggled: [], handles: 0, mobile: phone() }).run(
      RunScript.make({ card: $.props.card, chat: $.props.chat, script: $.props.script }),
    ),
  update: {
    ReceivedEffect: ($, { command, data, answer }) => {
      const plan = planOf(
        { command, data, ...(answer === null ? {} : { answer }) },
        $.model.mobile,
      );
      if (plan.kind === "ask")
        return $.evolve({ asked: plan.asked, typed: plan.asked.value, toggled: [] });
      if (plan.kind === "toast")
        return $.send(
          ToastProvider,
          ToastProviderMessage.RequestedToast({
            title: plan.title,
            text: plan.text,
            tone: plan.tone,
          }),
        );
      if (plan.kind === "copy") return $.run(WriteClipboard.make({ text: plan.text }));
      if (plan.kind === "compose")
        return $.emit(ScriptRunEvents.RequestedDraft({ text: plan.text }));
      if (answer === null) return $.model;
      if (plan.kind === "paste") return $.run(ReadClipboard.make({ ticket: answer }));
      if (plan.kind === "handle")
        return $.evolve({ handles: (held) => held + 1 }).run(
          sending($.props, answer, String($.model.handles + 1)),
        );
      return $.run(sending($.props, answer, plan.kind === "answer" ? plan.value : ""));
    },
    ReceivedOutput: ($, { text }) => $.emit(ScriptRunEvents.Wrote({ text })),
    ReceivedClipboard: ($, { ticket, text }) => $.run(sending($.props, ticket, text)),
    UpdatedAnswer: ($, { text }) => $.evolve({ typed: text }),
    ClosedDialog: ($, { closed }) => {
      const asked = $.model.asked;
      if (asked === null) return $.model;
      return $.evolve({ asked: null, typed: "", toggled: [] }).run(
        sending($.props, asked.ticket, answerOf(asked, closed, $.model.typed, $.model.toggled)),
      );
    },
    ToggledLabel: ($, { label }) =>
      $.evolve({
        toggled: (on) => (on.includes(label) ? on.filter((one) => one !== label) : [...on, label]),
      }),
    EndedRun: ($, { pipe }) => $.emit(ScriptRunEvents.Ended({ pipe })),
    FailedRun: ($, { reason, quiet }) =>
      $.emit(ScriptRunEvents.Failed({ reason: quiet ? "" : reason })),
  },
  view: (h, model) => h.div.children(model.asked !== null && Dialog(h, model, model.asked)),
});

export const ScriptRun = ScriptRunNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      RunScript.layer,
      SendAnswer.layer,
      WriteClipboard.layer,
      ReadClipboard.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
