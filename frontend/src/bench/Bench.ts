import { Command, Component, Query, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Predicate, Schema, Stream } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Characters_Entry } from "../api/generated.ts";
import { Taverne } from "../api/Taverne.ts";

const Line = Schema.Struct({ name: Schema.String, text: Schema.String });

const Stored = Schema.Array(Schema.Struct({ name: Schema.String, mes: Schema.String }));

/** What a failed call says: the server's `Failure` message when it sent one. */
const reasonOf = (failure: unknown): string => {
  const cause: unknown = Predicate.hasProperty(failure, "cause") ? failure.cause : undefined;
  const error: unknown = Predicate.hasProperty(cause, "error") ? cause.error : undefined;
  if (Predicate.hasProperty(error, "message") && Predicate.isString(error.message)) {
    return error.message;
  }
  return String(failure);
};

export const BenchMessage = UiSchema.TaggedEnum({
  ClickedCharacter: { stem: Schema.String },
  SucceededOpenChat: {
    card: Schema.String,
    chat: Schema.String,
    revision: Schema.String,
    lines: Schema.Array(Line),
  },
  FailedOpenChat: { reason: Schema.String },
  UpdatedDraft: { text: Schema.String },
  UpdatedModelId: { model: Schema.String },
  SubmittedDraft: {},
  SavedMessage: { revision: Schema.String },
  ReceivedText: { text: Schema.String },
  ReceivedReasoning: { text: Schema.String },
  FinishedReply: {
    revision: Schema.String,
    finish: Schema.String,
    error: Schema.NullOr(Schema.String),
  },
  FailedReply: { reason: Schema.String },
});

class ListCharacters extends Query.Service<ListCharacters>()("bench/ListCharacters", {
  success: Schema.Array(Characters_Entry),
  error: Schema.String,
  staleTime: "30 seconds",
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () =>
        taverne.listCharacters({ params: { limit: 100 } }).pipe(
          Effect.map((listed) => listed.characters),
          Effect.mapError(reasonOf),
        );
    }),
  );
}

class OpenChat extends Command.Service<OpenChat>()("bench/OpenChat", {
  args: { card: Schema.String },
  success: BenchMessage,
  mode: "switch",
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card }) =>
        Effect.gen(function* () {
          const chats = yield* taverne.listChats(card, undefined);
          const chat =
            chats.at(-1)?.name ?? (yield* taverne.createChat(card, { payload: {} })).name;
          const page = yield* taverne.readChat(card, chat, { params: { limit: 50 } });
          const stored = yield* Schema.decodeUnknownEffect(Stored)(page.messages);
          const lines = stored.map((message) => ({ name: message.name, text: message.mes }));
          return BenchMessage.SucceededOpenChat({ card, chat, revision: page.revision, lines });
        }).pipe(
          Effect.catch((failure) =>
            Effect.succeed(BenchMessage.FailedOpenChat({ reason: reasonOf(failure) })),
          ),
        );
    }),
  );
}

class StreamReply extends Command.Service<StreamReply>()("bench/StreamReply", {
  args: {
    card: Schema.String,
    chat: Schema.String,
    revision: Schema.String,
    text: Schema.String,
    model: Schema.String,
  },
  success: BenchMessage,
  stream: true,
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, revision, text, model }) =>
        taverne
          .replySse(card, chat, {
            payload: { revision, kind: "send", text, model: model === "" ? null : model },
          })
          .pipe(
            Stream.map(({ data }) => {
              if (data.type === "saved")
                return BenchMessage.SavedMessage({ revision: data.revision });
              if (data.type === "text") return BenchMessage.ReceivedText({ text: data.text });
              if (data.type === "reasoning") {
                return BenchMessage.ReceivedReasoning({ text: data.text });
              }
              if (data.type === "tools")
                return BenchMessage.SavedMessage({ revision: data.revision });
              return BenchMessage.FinishedReply({
                revision: data.revision,
                finish: data.finish,
                error: data.error?.message ?? null,
              });
            }),
            Stream.catch((failure) =>
              Stream.make(BenchMessage.FailedReply({ reason: reasonOf(failure) })),
            ),
          );
    }),
  );
}

const BenchModel = Schema.Struct({
  card: Schema.NullOr(Schema.String),
  chat: Schema.NullOr(Schema.String),
  revision: Schema.NullOr(Schema.String),
  lines: Schema.Array(Line),
  draft: Schema.String,
  model: Schema.String,
  streaming: Schema.Boolean,
  reasoning: Schema.String,
  reply: Schema.String,
  notice: Schema.String,
});
type BenchModel = typeof BenchModel.Type;

const BenchDef = Html.component({
  name: "Bench",
  model: BenchModel,
  message: BenchMessage,
  queries: { characters: { query: ListCharacters, args: () => ({}) } },
});

const submittedDraft = BenchDef.update("SubmittedDraft", ($) => {
  const { card, chat, revision, draft, model, streaming } = $.model;
  if (card === null || chat === null || revision === null || streaming || draft.trim() === "") {
    return $.model;
  }
  return $.evolve({
    lines: (lines) => [...lines, { name: "You", text: draft }],
    draft: "",
    streaming: true,
    reasoning: "",
    reply: "",
    notice: "",
  }).run(StreamReply.make({ card, chat, revision, text: draft, model }));
});

const finishedReply = BenchDef.update("FinishedReply", ($, { revision, finish, error }) =>
  $.evolve({
    revision,
    streaming: false,
    lines: (lines) =>
      $.model.reply === "" ? lines : [...lines, { name: $.model.card ?? "", text: $.model.reply }],
    reply: "",
    notice:
      finish === "stop" ? "" : `The reply ended: ${finish}${error === null ? "" : `, ${error}`}`,
  }),
);

const view = BenchDef.fragment((h, model: BenchModel) =>
  h.main(
    h.h1("taverne test bench"),
    h.section(
      h.h2("Characters"),
      AsyncResult.match(h.queries.characters, {
        onInitial: () => h.p("Loading characters…"),
        onFailure: ({ cause }) => h.p.attr("role", "alert").children(String(cause)),
        onSuccess: ({ value }) =>
          h.ul(
            value.map((character) =>
              h.li(
                h.button
                  .attr("type", "button")
                  .on("click", BenchMessage.ClickedCharacter({ stem: character.stem }))
                  .children(character.name),
              ),
            ),
          ),
      }),
    ),
    model.card !== null &&
      h.section(
        h.h2(`${model.card}: ${model.chat ?? "…"}`),
        h.ol(model.lines.map((line) => h.li(h.strong(`${line.name}: `), line.text))),
        model.reasoning !== "" && h.p.class("reasoning").children(model.reasoning),
        model.streaming && h.p.attr("aria-live", "polite").children(model.reply || "…"),
        h.form.on("submit", BenchMessage.SubmittedDraft()).children(
          h.label(
            "Model ",
            h.input
              .attrs({ name: "model", placeholder: "the preset's model" })
              .value(model.model)
              .on("input", ({ value }) => BenchMessage.UpdatedModelId({ model: value })),
          ),
          h.textarea
            .attrs({ name: "draft", "aria-label": "Message" })
            .value(model.draft)
            .on("input", ({ value }) => BenchMessage.UpdatedDraft({ text: value })),
          h.button.attr("type", "submit").disabled(model.streaming).children("Send"),
        ),
      ),
    model.notice !== "" && h.p.attr("role", "alert").children(model.notice),
  ),
);

const BenchNoDeps = BenchDef.make({
  init: () => ({
    card: null,
    chat: null,
    revision: null,
    lines: [],
    draft: "",
    model: "",
    streaming: false,
    reasoning: "",
    reply: "",
    notice: "",
  }),
  update: {
    ClickedCharacter: ($, { stem }) =>
      $.evolve({ card: stem, chat: null, lines: [], notice: "" }).run(
        OpenChat.make({ card: stem }),
      ),
    SucceededOpenChat: ($, { card, chat, revision, lines }) =>
      $.evolve({ card, chat, revision, lines }),
    FailedOpenChat: ($, { reason }) => $.evolve({ notice: reason }),
    UpdatedDraft: ($, { text }) => $.evolve({ draft: text }),
    UpdatedModelId: ($, { model }) => $.evolve({ model }),
    SubmittedDraft: submittedDraft,
    SavedMessage: ($, { revision }) => $.evolve({ revision }),
    ReceivedText: ($, { text }) => $.evolve({ reply: (reply) => reply + text }),
    ReceivedReasoning: ($, { text }) => $.evolve({ reasoning: (reasoning) => reasoning + text }),
    FinishedReply: finishedReply,
    FailedReply: ($, { reason }) => $.evolve({ streaming: false, notice: reason }),
  },
  view,
});

/** A bare page that proves the client against a running server: no design. */
export const Bench = BenchNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ListCharacters.layer, OpenChat.layer, StreamReply.layer).pipe(
      Layer.provide(Taverne.layer()),
    ),
  ),
);
