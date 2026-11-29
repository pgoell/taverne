import { Command, Component, Head, Mount, Router, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Predicate, Schema, Stream } from "effect";
import { AsyncResult } from "effect/reactivity";
import { SendHorizontal, Square } from "lucide";
import type { Chats_Summary, Reply_Streamed } from "../../api/generated.ts";
import { explain, Taverne, thumbnailUrl, withReason } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { glass } from "../../components/ui/glass.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { ListChats } from "../../queries/ListChats.ts";
import { ReadCharacter } from "../../queries/ReadCharacter.ts";
import { ReadChat } from "../../queries/ReadChat.ts";
import { ChatsTag } from "../../queries/tags.ts";
import { AppRoute } from "../../routes.ts";
import { CharacterPanel } from "./CharacterPanel.ts";
import { Message, type ChatPage as Page } from "./Message.ts";
import { MessageView, type Shown } from "./MessageView.ts";

const Reply = Schema.Struct({
  user: Schema.NullOr(Message),
  streamed: Message,
  revision: Schema.NullOr(Schema.String),
});
type Reply = typeof Reply.Type;

export const ChatPageMessage = UiSchema.TaggedEnum({
  UpdatedDraft: { text: Schema.String },
  SubmittedDraft: {},
  ClickedStop: {},
  ClickedNewChat: {},
  PickedChat: { chat: Schema.String },
  SavedMessage: { revision: Schema.String },
  ReceivedText: { text: Schema.String },
  ReceivedReasoning: { text: Schema.String },
  FinishedReply: { revision: Schema.String, error: Schema.NullOr(Schema.String) },
  FailedReply: { reason: Schema.String },
  SucceededCreateChat: { chat: Schema.String },
  FailedCreateChat: { reason: Schema.String },
});

type ChatPageMessage = typeof ChatPageMessage.Type;

const toMessage = (data: Reply_Streamed): ChatPageMessage | undefined => {
  switch (data.type) {
    case "saved":
      return ChatPageMessage.SavedMessage({ revision: data.revision });
    case "text":
      return ChatPageMessage.ReceivedText({ text: data.text });
    case "reasoning":
      return ChatPageMessage.ReceivedReasoning({ text: data.text });
    case "done":
      return ChatPageMessage.FinishedReply({
        revision: data.revision,
        error: data.error?.message ?? null,
      });
    default:
      return undefined;
  }
};

const orUndefined = <A, E>(result: AsyncResult.AsyncResult<A, E>): A | undefined =>
  AsyncResult.getOrElse(result, () => undefined);

class StreamReply extends Command.Service<StreamReply>()("chat/StreamReply", {
  args: { card: Schema.String, chat: Schema.String, revision: Schema.String, text: Schema.String },
  success: ChatPageMessage,
  stream: true,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, revision, text }) =>
        taverne.replySse(card, chat, { payload: { revision, kind: "send", text } }).pipe(
          Stream.map(({ data }) => toMessage(data)),
          Stream.filter(Predicate.isNotUndefined),
          Stream.catch((failure) =>
            Stream.fromEffect(
              Effect.map(explain(failure), (reason) => ChatPageMessage.FailedReply({ reason })),
            ),
          ),
        );
    }),
  );
}

class StopReply extends Command.Service<StopReply>()("chat/StopReply", {
  args: { card: Schema.String, chat: Schema.String },
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat }) => taverne.stopReply(card, chat, undefined).pipe(Effect.ignore);
    }),
  );
}

class CreateChat extends Command.Service<CreateChat>()("chat/CreateChat", {
  args: { card: Schema.String },
  success: ChatPageMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card }) =>
        withReason(taverne.createChat(card, { payload: {} })).pipe(
          Effect.match({
            onSuccess: ({ name }) => ChatPageMessage.SucceededCreateChat({ chat: name }),
            onFailure: (reason) => ChatPageMessage.FailedCreateChat({ reason }),
          }),
        );
    }),
  );
}

const ScrollToEnd = Mount.make(
  "ScrollToEnd",
  { args: { size: Schema.Number } },
  (node: HTMLElement, _args, changes) =>
    Effect.sync(() => {
      node.scrollTop = node.scrollHeight;
    }).pipe(
      Effect.andThen(
        Stream.runForEach(changes, () =>
          Effect.sync(() => {
            if (node.scrollHeight - node.scrollTop - node.clientHeight < 240) {
              node.scrollTop = node.scrollHeight;
            }
          }),
        ),
      ),
      Effect.andThen(Effect.never),
      Effect.as(Component.noop),
    ),
);

const ChatPageModel = Schema.Struct({
  draft: Schema.String,
  reply: Schema.NullOr(Reply),
  notice: Schema.String,
});
type ChatPageModel = typeof ChatPageModel.Type;

const chatName = (chat: string | undefined, chats: ReadonlyArray<Chats_Summary>) =>
  chat ?? chats[0]?.name;

const ChatPageDef = Html.component({
  name: "ChatPage",
  props: Schema.Struct({ card: Schema.String, chat: Schema.optional(Schema.String) }),
  model: ChatPageModel,
  message: ChatPageMessage,
  queries: {
    chats: { query: ListChats, args: ({ props }) => ({ card: props.card }) },
    character: { query: ReadCharacter, args: ({ props }) => ({ card: props.card }) },
    page: {
      query: ReadChat,
      args: ({ props, queries }) => {
        const chat = chatName(
          props.chat,
          AsyncResult.getOrElse(queries.chats, () => []),
        );
        return chat === undefined ? undefined : { card: props.card, chat };
      },
    },
  },
  restore: (model) => ({ ...model, reply: null }),
});

const streamedFrom = (name: string): Message => ({
  name,
  is_user: false,
  mes: "",
  send_date: Date.now(),
});

const streaming = (model: ChatPageModel) => model.reply !== null && model.reply.revision === null;

const submittedDraft = ChatPageDef.update("SubmittedDraft", ($) => {
  const page = orUndefined($.queries.page);
  const chat = chatName(
    $.props.chat,
    AsyncResult.getOrElse($.queries.chats, () => []),
  );
  const text = $.model.draft.trim();
  if (page === undefined || chat === undefined || streaming($.model)) return $.model;
  const name = orUndefined($.queries.character)?.name ?? $.props.card;
  return $.evolve({
    draft: "",
    notice: "",
    reply: {
      user: text === "" ? null : { name: "You", is_user: true, mes: text, send_date: Date.now() },
      streamed: streamedFrom(name),
      revision: null,
    },
  }).run(StreamReply.make({ card: $.props.card, chat, revision: page.revision, text }));
});

const growStreamed =
  (grow: (message: Message) => Message) =>
  (reply: Reply | null): Reply | null =>
    reply === null ? null : { ...reply, streamed: grow(reply.streamed) };

const primaryButton =
  "inline-flex h-9 items-center gap-2 rounded-md bg-primary px-4 text-sm font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:opacity-50";

const shownMessages = (page: Page | undefined, reply: Reply | null): ReadonlyArray<Shown> => {
  const start = page?.start ?? 0;
  const stored = (page?.messages ?? []).map(
    (message, offset): Shown => ({
      key: String(start + offset),
      index: start + offset,
      message,
      streaming: false,
    }),
  );
  if (reply === null || (reply.revision !== null && reply.revision === page?.revision))
    return stored;
  const next = start + stored.length;
  const live =
    reply.user === null
      ? []
      : [{ key: "pending-user", index: next, message: reply.user, streaming: false }];
  return [
    ...stored,
    ...live,
    {
      key: "pending-reply",
      index: next + live.length,
      message: reply.streamed,
      streaming: reply.revision === null,
    },
  ];
};

const sizeOf = (shown: ReadonlyArray<Shown>) =>
  shown.reduce(
    (size, { message }) => size + message.mes.length + (message.extra?.reasoning?.length ?? 0),
    shown.length,
  );

const Header = (
  h: Html.H<ChatPageMessage>,
  options: {
    readonly card: string;
    readonly name: string;
    readonly chat: string | undefined;
    readonly chats: ReadonlyArray<Chats_Summary>;
    readonly total: number;
  },
) =>
  h.header.class(cn("flex h-14 shrink-0 items-center gap-3 border-b border-border px-5")).children(
    h.img
      .class(cn("size-8 rounded-full object-cover ring-2 ring-border"))
      .attrs({ src: thumbnailUrl(options.card), alt: "" }),
    h.h1.class(cn("font-semibold")).children(options.name),
    options.chats.length > 0 &&
      h.select
        .class(
          cn(
            "max-w-72 truncate rounded-md border border-border bg-input px-2 py-1 text-xs text-muted-foreground",
          ),
        )
        .attr("aria-label", "Chat")
        .value(options.chat ?? "")
        .on("change", ({ value }) => ChatPageMessage.PickedChat({ chat: value }))
        .children(
          ...options.chats.map((chat) => h.option.attr("value", chat.name).children(chat.name)),
        ),
    h.button
      .class(
        cn(
          "rounded-md px-2 py-1 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
        ),
      )
      .attr("type", "button")
      .on("click", ChatPageMessage.ClickedNewChat())
      .children("New chat"),
    h.span
      .class(cn("ml-auto rounded-full bg-muted px-2.5 py-1 text-xs text-muted-foreground"))
      .children(`${options.total} ${options.total === 1 ? "message" : "messages"}`),
  );

const Composer = (
  h: Html.H<ChatPageMessage>,
  options: {
    readonly name: string;
    readonly draft: string;
    readonly streaming: boolean;
    readonly ready: boolean;
  },
) =>
  h.form
    .class(
      cn(
        "mx-5 mb-4 flex items-end gap-2 rounded-2xl border border-border bg-input py-2 pr-2 pl-4 focus-within:border-primary/50",
      ),
    )
    .on("submit", ChatPageMessage.SubmittedDraft())
    .children(
      h.textarea
        .class(
          cn(
            "max-h-56 min-h-10 flex-1 resize-none bg-transparent py-2 text-[15px] leading-6 outline-none placeholder:text-muted-foreground",
          ),
        )
        .attrs({
          "aria-label": "Message",
          placeholder: `Message ${options.name}…`,
          rows: String(Math.min(8, Math.max(1, options.draft.split("\n").length))),
        })
        .value(options.draft)
        .on("input", ({ value }) => ChatPageMessage.UpdatedDraft({ text: value }))
        .on(
          "keydown",
          ({ key, shift, composing }) =>
            key === "Enter" && !shift && !composing ? ChatPageMessage.SubmittedDraft() : undefined,
          { preventDefault: true },
        ),
      options.streaming
        ? h.button
            .class(
              cn(
                "flex size-10 items-center justify-center rounded-xl bg-foreground text-background transition-opacity hover:opacity-90",
              ),
            )
            .attrs({ type: "button", "aria-label": "Stop" })
            .on("click", ChatPageMessage.ClickedStop())
            .children(Icon(h, Square, "size-4 fill-current"))
        : h.button
            .class(
              cn(
                "flex size-10 items-center justify-center rounded-xl bg-primary text-primary-foreground transition-colors hover:bg-primary/90 disabled:opacity-40",
              ),
            )
            .attrs({ type: "submit", "aria-label": "Send" })
            .disabled(!options.ready)
            .children(Icon(h, SendHorizontal)),
    );

const view = ChatPageDef.fragment((h, model: ChatPageModel) => {
  const card = h.props.card;
  const chats = AsyncResult.getOrElse(h.queries.chats, () => []);
  const chat = chatName(h.props.chat, chats);
  const page = orUndefined(h.queries.page);
  const character = orUndefined(h.queries.character);
  const shown = shownMessages(page, model.reply);
  return h.div.class(cn("flex min-w-0 flex-1 gap-3")).children(
    h.main.class(cn(glass, "flex min-w-0 flex-1 flex-col overflow-hidden")).children(
      Header(h, { card, name: character?.name ?? card, chat, chats, total: page?.total ?? 0 }),
      AsyncResult.isFailure(h.queries.page) || AsyncResult.isFailure(h.queries.chats)
        ? h.p
            .class(cn("m-auto text-destructive"))
            .attr("role", "alert")
            .children("This chat could not be read.")
        : AsyncResult.isSuccess(h.queries.chats) && chat === undefined
          ? h.div
              .class(cn("m-auto flex flex-col items-center gap-3"))
              .children(
                h.p
                  .class(cn("text-muted-foreground"))
                  .children("No chats with this character yet."),
                h.button
                  .class(cn(primaryButton))
                  .attr("type", "button")
                  .on("click", ChatPageMessage.ClickedNewChat())
                  .children("Start a chat"),
              )
          : h.div
              .class(cn("flex-1 overflow-y-auto"))
              .onMount(ScrollToEnd({ size: sizeOf(shown) }))
              .children(
                h.div
                  .class(cn("mx-auto flex max-w-[56rem] flex-col gap-6 px-7 py-6"))
                  .children(...shown.map((message) => MessageView(h, card, message))),
              ),
      model.notice !== "" &&
        h.p
          .class(cn("mx-5 mb-2 rounded-md bg-destructive/15 px-3 py-2 text-sm text-destructive"))
          .attr("role", "alert")
          .children(model.notice),
      Composer(h, {
        name: character?.name ?? card,
        draft: model.draft,
        streaming: streaming(model),
        ready: page !== undefined,
      }),
    ),
    CharacterPanel(h, { card, character, messages: page?.total ?? 0 }),
  );
});

const ChatPageNoDepsInner = ChatPageDef.make({
  init: () => ({ draft: "", reply: null, notice: "" }),
  update: {
    UpdatedDraft: ($, { text }) => $.evolve({ draft: text }),
    SubmittedDraft: submittedDraft,
    ClickedStop: ($) => {
      const chat = chatName(
        $.props.chat,
        AsyncResult.getOrElse($.queries.chats, () => []),
      );
      return chat === undefined ? $.model : $.run(StopReply.make({ card: $.props.card, chat }));
    },
    ClickedNewChat: ($) => $.run(CreateChat.make({ card: $.props.card })),
    PickedChat: ($, { chat }) =>
      $.run(
        Router.push(
          AppRoute,
          AppRoute.Chat({ params: { card: $.props.card }, search: { chat } }),
        ).pipe(Command.asNoop),
      ),
    SavedMessage: ($) => $.model,
    ReceivedText: ($, { text }) =>
      $.evolve({ reply: growStreamed((message) => ({ ...message, mes: message.mes + text })) }),
    ReceivedReasoning: ($, { text }) =>
      $.evolve({
        reply: growStreamed((message) => ({
          ...message,
          extra: { ...message.extra, reasoning: (message.extra?.reasoning ?? "") + text },
        })),
      }),
    FinishedReply: ($, { revision, error }) =>
      $.evolve({
        reply: (reply) => (reply === null ? null : { ...reply, revision }),
        notice: error ?? "",
      }),
    FailedReply: ($, { reason }) => $.evolve({ reply: null, notice: reason }),
    SucceededCreateChat: ($, { chat }) =>
      $.run(
        Router.push(
          AppRoute,
          AppRoute.Chat({ params: { card: $.props.card }, search: { chat } }),
        ).pipe(Command.asNoop),
      ),
    FailedCreateChat: ($, { reason }) => $.evolve({ notice: reason }),
  },
  head: ({ props }) => [Head.title(props.card)],
  view,
});

/** A chat with one character: its messages on Echo cards, the composer, and the character beside them. */
export const ChatPageNoDeps = ChatPageNoDepsInner;

export const ChatPage = ChatPageNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ListChats.layer,
      ReadCharacter.layer,
      ReadChat.layer,
      StreamReply.layer,
      StopReply.layer,
      CreateChat.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
