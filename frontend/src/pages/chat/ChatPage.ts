import { Command, Component, Head, Mount, Router } from "@effect/ui";
import { Html, HtmlSubscription } from "@effect/ui/html";
import { Effect, Layer, Schema, Stream } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Changes } from "../../api/Changes.ts";
import type { Chats_Summary } from "../../api/generated.ts";
import { Taverne } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { glass } from "../../components/ui/glass.ts";
import { ReadCharacter } from "../../queries/characters/ReadCharacter.ts";
import { ListChats } from "../../queries/chats/ListChats.ts";
import { ReadChat } from "../../queries/chats/ReadChat.ts";
import { ReadPrompt } from "../../queries/chats/ReadPrompt.ts";
import { type Arriving, RemoteReply } from "../../queries/chats/RemoteReply.ts";
import { ListPersonas } from "../../queries/settings/ListPersonas.ts";
import { AppRoute } from "../../routes.ts";
import {
  BranchChat,
  ChatPageMessage,
  CopyText,
  CreateChat,
  DeleteChat,
  DeleteMessage,
  EditMessage,
  HideMessage,
  PickSwipe,
  RenameChat,
  StopReply,
  StreamReply,
  WaitForUndo,
} from "./actions.ts";
import { Composer, Header, NoChats } from "./ChatFrame.ts";
import { type Controls, nextSwipe, type Shown } from "./messages/Controls.ts";
import { ScrollToMessage } from "./messages/jump.ts";
import { Message, type ChatPage as Page } from "./messages/Message.ts";
import { MessageView } from "./messages/MessageView.ts";
import { lastOf, placed, streamedFrom } from "./messages/placed.ts";
import { UndoBar } from "./messages/UndoBar.ts";
import { SidePanel } from "./panels/SidePanel.ts";
import { lockedPersona, personaFor, personaNameOf } from "./persona/Persona.ts";

const Reply = Schema.Struct({
  at: Schema.NullOr(Schema.Number),
  user: Schema.NullOr(Message),
  streamed: Message,
  from: Schema.String,
  revision: Schema.NullOr(Schema.String),
});
type Reply = typeof Reply.Type;

const orUndefined = <A, E>(result: AsyncResult.AsyncResult<A, E>): A | undefined =>
  AsyncResult.getOrElse(result, () => undefined);

/** How far back a chat opened on one message reads, the most a page may hold. */
const reach = 1000;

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

/** The scroller opens on message `at`, or at the chat's end when it has none. */
const scrollerFor = (at: number | undefined, size: number) =>
  at === undefined ? ScrollToEnd({ size }) : ScrollToMessage({ at, size });

const ChatPageModel = Schema.Struct({
  draft: Schema.String,
  reply: Schema.NullOr(Reply),
  notice: Schema.String,
  editing: Schema.NullOr(Schema.Struct({ index: Schema.Number, text: Schema.String })),
  deleting: Schema.NullOr(Schema.Struct({ index: Schema.Number, token: Schema.Number })),
  inspecting: Schema.Boolean,
  /** Whether a reply is streaming into the draft instead of into the chat. `reply` stays null. */
  impersonating: Schema.Boolean,
  about: Schema.Boolean,
  renaming: Schema.NullOr(Schema.String),
  confirmingChatDelete: Schema.Boolean,
});
type ChatPageModel = typeof ChatPageModel.Type;

const chatName = (chat: string | undefined, chats: ReadonlyArray<Chats_Summary>) =>
  chat ?? chats[0]?.name;

const ChatPageDef = Html.component({
  name: "ChatPage",
  props: Schema.Struct({
    card: Schema.String,
    chat: Schema.optional(Schema.String),
    at: Schema.optional(Schema.Number),
  }),
  model: ChatPageModel,
  message: ChatPageMessage,
  queries: {
    chats: { query: ListChats, args: ({ props }) => ({ card: props.card }) },
    character: { query: ReadCharacter, args: ({ props }) => ({ card: props.card }) },
    personas: { query: ListPersonas, args: () => ({}) },
    page: {
      query: ReadChat,
      args: ({ props, queries }) => {
        const chat = chatName(
          props.chat,
          AsyncResult.getOrElse(queries.chats, () => []),
        );
        return chat === undefined
          ? undefined
          : { card: props.card, chat, ...(props.at === undefined ? {} : { limit: reach }) };
      },
    },
    remote: {
      query: RemoteReply,
      args: ({ props, queries }) => {
        const chat = chatName(
          props.chat,
          AsyncResult.getOrElse(queries.chats, () => []),
        );
        return chat === undefined ? undefined : { card: props.card, chat };
      },
    },
    prompt: {
      query: ReadPrompt,
      debounce: "400 millis",
      args: ({ props, queries, model }) => {
        const chat = chatName(
          props.chat,
          AsyncResult.getOrElse(queries.chats, () => []),
        );
        const page = AsyncResult.getOrElse(queries.page, () => undefined);
        return !model.inspecting ||
          replying(model.reply, page) ||
          chat === undefined ||
          page === undefined
          ? undefined
          : { card: props.card, chat, revision: page.revision, text: model.draft };
      },
    },
  },
  restore: (model) => ({
    ...model,
    reply: null,
    editing: null,
    deleting: null,
    impersonating: false,
    renaming: null,
    confirmingChatDelete: false,
  }),
});

type State = {
  readonly props: { readonly card: string; readonly chat?: string | undefined };
  readonly queries: {
    readonly chats: AsyncResult.AsyncResult<ReadonlyArray<Chats_Summary>, unknown>;
    readonly page: AsyncResult.AsyncResult<Page, unknown>;
  };
};

/** The open chat and the page of it on screen, once both are known. */
const target = ($: State) => {
  const chat = chatName(
    $.props.chat,
    AsyncResult.getOrElse($.queries.chats, () => []),
  );
  const page = orUndefined($.queries.page);
  return chat === undefined || page === undefined
    ? undefined
    : { card: $.props.card, chat, page, revision: page.revision };
};

const streaming = (model: ChatPageModel) => model.reply !== null && model.reply.revision === null;

/** Whether a reply is being generated at all, into the chat or into the draft. Only one runs. */
const generating = (model: ChatPageModel) => streaming(model) || model.impersonating;

/** Whether a reply is on screen that the page does not show yet: still streaming, or not read back. */
const replying = (reply: Reply | null, page: Page | undefined) =>
  reply !== null && (reply.revision === null || page?.revision === reply.from);

const submittedDraft = ChatPageDef.update("SubmittedDraft", ($) => {
  const open = target($);
  const text = $.model.draft.trim();
  if (
    open === undefined ||
    generating($.model) ||
    $.model.editing !== null ||
    $.model.deleting !== null
  )
    return $.model;
  const name = orUndefined($.queries.character)?.name ?? $.props.card;
  const writer = personaNameOf(
    personaFor(orUndefined($.queries.personas), lockedPersona(open.page.header)),
  );
  return $.evolve({
    draft: "",
    notice: "",
    reply: {
      at: null,
      user: text === "" ? null : { name: writer, is_user: true, mes: text, send_date: Date.now() },
      streamed: streamedFrom(name),
      from: open.revision,
      revision: null,
    },
  }).run(StreamReply.make({ ...open, kind: "send", text }));
});

const askedReply = ChatPageDef.update("AskedReply", ($, { kind }) => {
  const open = target($);
  if (
    open === undefined ||
    generating($.model) ||
    $.model.editing !== null ||
    $.model.deleting !== null
  )
    return $.model;
  const name = orUndefined($.queries.character)?.name ?? $.props.card;
  const where = placed(kind, open.page, name);
  if (where === undefined) return $.model;
  return $.evolve({
    notice: "",
    reply: { ...where, user: null, from: open.revision, revision: null },
  }).run(StreamReply.make({ ...open, kind, text: "" }));
});

/**
 * Asks the model to write the user's next turn. The chat keeps none of it, so
 * the text streams into the draft for the user to change and send.
 */
const clickedImpersonate = ChatPageDef.update("ClickedImpersonate", ($) => {
  const open = target($);
  if (
    open === undefined ||
    generating($.model) ||
    $.model.editing !== null ||
    $.model.deleting !== null
  )
    return $.model;
  return $.evolve({ draft: "", notice: "", impersonating: true }).run(
    StreamReply.make({ ...open, kind: "impersonate", text: "" }),
  );
});

const growStreamed =
  (grow: (message: Message) => Message) =>
  (reply: Reply | null): Reply | null =>
    reply === null ? null : { ...reply, streamed: grow(reply.streamed) };

const shownMessages = (
  page: Page | undefined,
  reply: Reply | null,
  deleting: number | null,
): ReadonlyArray<Shown> => {
  const start = page?.start ?? 0;
  const stored = (page?.messages ?? [])
    .map(
      (message, offset): Shown => ({
        key: String(start + offset),
        index: start + offset,
        message,
        streaming: false,
        stored: true,
      }),
    )
    .filter(({ index }) => index !== deleting);
  if (reply === null || !replying(reply, page)) return stored;
  const streamed = (index: number): Shown => ({
    key: reply.at === null ? "pending-reply" : String(index),
    index,
    message: reply.streamed,
    streaming: reply.revision === null,
    stored: false,
  });
  if (reply.at !== null) {
    const at = reply.at;
    return [...stored.filter(({ index }) => index < at), streamed(at)];
  }
  const next = start + (page?.messages.length ?? 0);
  const user: ReadonlyArray<Shown> =
    reply.user === null
      ? []
      : [
          {
            key: "pending-user",
            index: next,
            message: reply.user,
            streaming: false,
            stored: false,
          },
        ];
  return [...stored, ...user, streamed(next + user.length)];
};

/** The messages on screen, then the reply arriving from elsewhere while this page streams none. */
const withRemote = (
  shown: ReadonlyArray<Shown>,
  page: Page | undefined,
  arriving: Arriving | null,
): ReadonlyArray<Shown> => {
  if (arriving === null || page === undefined) return shown;
  return [
    ...shown,
    {
      key: "remote-reply",
      index: page.start + page.messages.length,
      message: {
        name: arriving.speaker,
        mes: arriving.text,
        ...(arriving.reasoning === "" ? {} : { extra: { reasoning: arriving.reasoning } }),
      },
      streaming: true,
      stored: false,
    },
  ];
};

const sizeOf = (shown: ReadonlyArray<Shown>) =>
  shown.reduce(
    (size, { message }) => size + message.mes.length + (message.extra?.reasoning?.length ?? 0),
    shown.length,
  );

const controlsOf = (model: ChatPageModel, page: Page | undefined): Controls => ({
  busy: replying(model.reply, page) || model.deleting !== null,
  last: (page?.total ?? 0) - 1,
  editing: model.editing,
});

const view = ChatPageDef.fragment((h, model: ChatPageModel) => {
  const card = h.props.card;
  const chats = AsyncResult.getOrElse(h.queries.chats, () => []);
  const chat = chatName(h.props.chat, chats);
  const page = orUndefined(h.queries.page);
  const character = orUndefined(h.queries.character);
  const name = character?.name ?? card;
  const total = page?.total ?? 0;
  const shown = withRemote(
    shownMessages(page, model.reply, model.deleting?.index ?? null),
    page,
    replying(model.reply, page) ? null : (orUndefined(h.queries.remote) ?? null),
  );
  const controls = controlsOf(model, page);
  const locked = lockedPersona(page?.header);
  const persona = personaFor(orUndefined(h.queries.personas), locked);
  const failed = AsyncResult.isFailure(h.queries.page) || AsyncResult.isFailure(h.queries.chats);
  const noChat = AsyncResult.isSuccess(h.queries.chats) && chat === undefined;
  return h.div.class(cn("flex min-w-0 flex-1 gap-3")).children(
    h.main.class(cn(glass, "relative flex min-w-0 flex-1 flex-col overflow-hidden")).children(
      Header(h, {
        card,
        name,
        chat,
        chats,
        total,
        inspecting: model.inspecting,
        about: model.about,
        renaming: model.renaming,
        confirmingDelete: model.confirmingChatDelete,
      }),
      failed
        ? h.p
            .class(cn("m-auto text-destructive"))
            .attr("role", "alert")
            .children("This chat could not be read.")
        : noChat
          ? NoChats(h)
          : h.div
              .class(cn("flex-1 overflow-y-auto"))
              .onMount(scrollerFor(h.props.at, sizeOf(shown) + model.draft.length))
              .children(
                h.div
                  .class(cn("mx-auto flex max-w-[56rem] flex-col gap-6 px-3 py-4 sm:px-7 sm:py-6"))
                  .children(
                    ...shown.map((message) => MessageView(h, card, message, controls, persona)),
                  ),
              ),
      model.deleting !== null && UndoBar(h),
      model.notice !== "" &&
        h.p
          .class(
            cn("mx-2 mb-2 rounded-md bg-destructive/15 px-3 py-2 text-sm text-destructive sm:mx-5"),
          )
          .attr("role", "alert")
          .children(model.notice),
      Composer(h, {
        card,
        chat,
        locked,
        name,
        draft: model.draft,
        streaming: streaming(model),
        impersonating: model.impersonating,
        ready: page !== undefined && model.deleting === null,
      }),
    ),
    SidePanel(h, {
      card,
      character,
      messages: total,
      inspecting: model.inspecting,
      about: model.about,
      prompt: h.queries.prompt,
    }),
  );
});

const openChat = (card: string, chat: string) =>
  Router.push(AppRoute, AppRoute.Chat({ params: { card }, search: { chat } })).pipe(Command.asNoop);

/** A chat with one character: its messages on Echo cards, the composer, and the character beside them. */
export const ChatPageNoDeps = ChatPageDef.make({
  init: () => ({
    draft: "",
    reply: null,
    notice: "",
    editing: null,
    deleting: null,
    inspecting: false,
    impersonating: false,
    about: false,
    renaming: null,
    confirmingChatDelete: false,
  }),
  update: {
    UpdatedDraft: ($, { text }) => $.evolve({ draft: text }),
    SubmittedDraft: submittedDraft,
    AskedReply: askedReply,
    ClickedImpersonate: clickedImpersonate,
    ClickedStop: ($) => {
      const open = target($);
      return open === undefined ? $.model : $.run(StopReply.make(open));
    },
    ClickedNewChat: ($) => $.run(CreateChat.make({ card: $.props.card })),
    ClickedInspect: ($) => $.evolve({ inspecting: (on) => !on, about: () => false }),
    ClickedAbout: ($) => $.evolve({ about: (on) => !on, inspecting: () => false }),
    PickedChat: ($, { chat }) =>
      $.evolve({ confirmingChatDelete: false }).run(openChat($.props.card, chat)),
    SavedMessage: ($) => $.model,
    ReceivedText: ($, { text }) =>
      $.model.impersonating
        ? $.evolve({ draft: (draft) => draft + text })
        : $.evolve({ reply: growStreamed((message) => ({ ...message, mes: message.mes + text })) }),
    ReceivedReasoning: ($, { text }) =>
      $.evolve({
        reply: growStreamed((message) => ({
          ...message,
          extra: { ...message.extra, reasoning: (message.extra?.reasoning ?? "") + text },
        })),
      }),
    FinishedReply: ($, { revision, error, text }) =>
      $.model.impersonating
        ? $.evolve({
            impersonating: false,
            draft: (draft) => text ?? draft,
            notice: error ?? "",
          })
        : $.evolve({
            reply: (reply) =>
              reply === null || reply.from === revision ? null : { ...reply, revision },
            notice: error ?? "",
          }),
    FailedReply: ($, { reason }) => $.evolve({ reply: null, impersonating: false, notice: reason }),
    ClickedEdit: ($, { index, text }) =>
      replying($.model.reply, orUndefined($.queries.page)) || $.model.deleting !== null
        ? $.model
        : $.evolve({ editing: { index, text } }),
    UpdatedEdit: ($, { text }) =>
      $.evolve({ editing: (editing) => (editing === null ? null : { ...editing, text }) }),
    SubmittedEdit: ($) => {
      const open = target($);
      const editing = $.model.editing;
      if (open === undefined || editing === null) return $.model;
      return $.evolve({ editing: null, notice: "" }).run(
        EditMessage.make({ ...open, index: editing.index, text: editing.text }),
      );
    },
    CancelledEdit: ($) => $.evolve({ editing: null }),
    ClickedCopy: ($, { text }) => $.run(CopyText.make({ text })),
    ClickedBranch: ($, { index }) => {
      const open = target($);
      return open === undefined || $.model.deleting !== null
        ? $.model
        : $.run(BranchChat.make({ ...open, index }));
    },
    ClickedHide: ($, { index, hidden }) => {
      const open = target($);
      return open === undefined || $.model.deleting !== null
        ? $.model
        : $.run(HideMessage.make({ ...open, index, hidden }));
    },
    ClickedDelete: ($, { index }) => {
      const open = target($);
      if (open === undefined || replying($.model.reply, open.page) || $.model.deleting !== null)
        return $.model;
      const token = Date.now();
      return $.evolve({ deleting: { index, token } }).run(WaitForUndo.make({ index, token }));
    },
    ClickedUndo: ($) => $.evolve({ deleting: null }),
    ClickedDeleteNow: ($) => {
      const open = target($);
      const pending = $.model.deleting;
      return open === undefined || pending === null
        ? $.model
        : $.evolve({ deleting: null }).run(DeleteMessage.make({ ...open, index: pending.index }));
    },
    CompletedWaitForUndo: ($, { index, token }) => {
      const open = target($);
      if (open === undefined || $.model.deleting?.token !== token) return $.model;
      return $.evolve({ deleting: null }).run(DeleteMessage.make({ ...open, index }));
    },
    PickedSwipe: ($, { index, swipe }) => {
      const open = target($);
      return open === undefined || replying($.model.reply, open.page)
        ? $.model
        : $.run(PickSwipe.make({ ...open, index, swipe }));
    },
    ChangedChat: ($) => $.model,
    OpenedChat: ($, { chat }) =>
      $.evolve({ confirmingChatDelete: false }).run(openChat($.props.card, chat)),
    ClickedRenameChat: ($) => $.evolve({ renaming: target($)?.chat ?? null }),
    UpdatedChatName: ($, { text }) => $.evolve({ renaming: text }),
    SubmittedChatName: ($) => {
      const open = target($);
      const name = $.model.renaming?.trim() ?? "";
      if (open === undefined || name === "" || name === open.chat)
        return $.evolve({ renaming: null });
      return $.evolve({ renaming: null, notice: "" }).run(RenameChat.make({ ...open, name }));
    },
    CancelledChatName: ($) => $.evolve({ renaming: null }),
    ClickedDeleteChat: ($) => {
      const open = target($);
      if (open === undefined || replying($.model.reply, open.page)) return $.model;
      return $.model.confirmingChatDelete
        ? $.evolve({ confirmingChatDelete: false }).run(DeleteChat.make(open))
        : $.evolve({ confirmingChatDelete: true });
    },
    DeletedChat: ($) =>
      $.run(
        Router.push(AppRoute, AppRoute.Chat({ params: { card: $.props.card } })).pipe(
          Command.asNoop,
        ),
      ),
    FailedChange: ($, { reason }) => $.evolve({ notice: reason }),
  },
  subscriptions: ($) => {
    const open = target($);
    const last = open === undefined ? undefined : lastOf(open.page);
    return [
      open !== undefined &&
        last !== undefined &&
        last.is_user !== true &&
        !replying($.model.reply, open.page) &&
        $.model.editing === null &&
        $.model.deleting === null &&
        HtmlSubscription.onDocument(
          "keydown",
          ({ key, editable, ctrl, meta, alt, defaultPrevented }) => {
            if (editable || ctrl || meta || alt || defaultPrevented) return undefined;
            const index = open.page.total - 1;
            const at = last.swipe_id ?? 0;
            if (key === "ArrowLeft" && at > 0)
              return ChatPageMessage.PickedSwipe({ index, swipe: at - 1 });
            return key === "ArrowRight" ? nextSwipe(index, last) : undefined;
          },
          { preventDefault: true },
        ),
    ];
  },
  head: ({ props }) => [Head.title(props.card)],
  view,
});

export const ChatPage = ChatPageNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ListChats.layer,
      ListPersonas.layer,
      ReadCharacter.layer,
      ReadChat.layer,
      ReadPrompt.layer,
      StreamReply.layer,
      StopReply.layer,
      CreateChat.layer,
      BranchChat.layer,
      EditMessage.layer,
      HideMessage.layer,
      DeleteMessage.layer,
      RenameChat.layer,
      DeleteChat.layer,
      PickSwipe.layer,
      WaitForUndo.layer,
      CopyText.layer,
      RemoteReply.layer,
    ).pipe(Layer.provide(Layer.merge(Taverne.layer(), Changes.layer))),
  ),
);
