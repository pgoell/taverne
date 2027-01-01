import { Command, Router } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import type { Chats_Summary, Personas_Listed } from "../../../api/generated.ts";
import { LightboxState } from "../../../components/lightbox/Lightbox.ts";
import { ListCharacters } from "../../../queries/characters/ListCharacters.ts";
import { ReadCharacter } from "../../../queries/characters/ReadCharacter.ts";
import { ReadGroup } from "../../../queries/characters/ReadGroup.ts";
import { ListChats } from "../../../queries/chats/ListChats.ts";
import { byOwner, Owner } from "../../../queries/chats/Owner.ts";
import { ReadChat } from "../../../queries/chats/ReadChat.ts";
import { ReadPrompt } from "../../../queries/chats/ReadPrompt.ts";
import { RemoteReply } from "../../../queries/chats/RemoteReply.ts";
import { ListPersonas } from "../../../queries/settings/ListPersonas.ts";
import { ListDisplayScripts } from "../../../queries/settings/media/ListDisplayScripts.ts";
import { ReadExternalMedia } from "../../../queries/settings/media/ReadExternalMedia.ts";
import { ReadMessageLook } from "../../../queries/settings/media/ReadMessageLook.ts";
import { orUndefined } from "../../../queries/tags.ts";
import { AppRoute, chatRoute } from "../../../routes.ts";
import { ReadCaptionSettings } from "../../settings/extensions/caption/queries.ts";
import {
  type AskedKind,
  ChatPageEvents,
  ChatPageMessage,
  DeleteMessage,
  PickSwipe,
  WaitForUndo,
} from "../actions.ts";
import { Picture } from "../extensions/caption/PictureRow.ts";
import type { Message, ChatPage as Page } from "../messages/Message.ts";
import { Earlier, Reply, replying, started } from "../messages/reply/Pending.ts";
import { StreamReply } from "../messages/reply/Stream.ts";
import { lockedPersona, personaFor, userNameOf } from "../persona/Persona.ts";
import { ScriptCommands } from "../script/Completion.ts";
import { Composing, forgotten } from "../script/composing.ts";

/** How far back a chat opened on one message reads, the most a page may hold. */
const reach = 1000;

/** What a send cleared from the composer, while the chat may still not hold it. */
export const Sent = Schema.Struct({
  draft: Schema.String,
  picture: Schema.NullOr(Picture),
  chat: Schema.String,
});
export type Sent = typeof Sent.Type;

export const ChatPageModel = Schema.Struct({
  draft: Schema.String,
  ...Composing.fields,
  reply: Schema.NullOr(Reply),
  notice: Schema.String,
  editing: Schema.NullOr(
    Schema.Struct({
      index: Schema.Number,
      text: Schema.String,
      chat: Schema.String,
      revision: Schema.String,
      /** `stampOf` the message the edit opened on. */
      stamp: Schema.String,
      saving: Schema.Boolean,
      /** Whether the last save failed and the page has not moved past `revision` since. */
      refused: Schema.Boolean,
    }),
  ),
  deleting: Schema.NullOr(
    Schema.Struct({
      index: Schema.Number,
      token: Schema.Number,
      from: Schema.Boolean,
      chat: Schema.String,
      revision: Schema.String,
    }),
  ),
  swiping: Schema.NullOr(Schema.Struct({ chat: Schema.String, from: Schema.String })),
  searching: Schema.Boolean,
  history: Schema.Boolean,
  inspecting: Schema.Boolean,
  noting: Schema.Boolean,
  summarizing: Schema.Boolean,
  /** Whether a reply is streaming into the draft instead of into the chat. `reply` stays null. */
  impersonating: Schema.Boolean,
  about: Schema.Boolean,
  tray: Schema.Boolean,
  renaming: Schema.NullOr(Schema.String),
  confirmingChatDelete: Schema.Boolean,
  menu: Schema.Boolean,
  more: Schema.NullOr(Schema.Number),
  source: Schema.NullOr(Schema.Number),
  picking: Schema.Boolean,
  picture: Schema.NullOr(Picture),
  /**
   * What the send under way took out of the composer, until the chat holds
   * the message. A send that reaches nothing puts it back.
   */
  sent: Schema.NullOr(Sent),
  /** A send whose stream dropped before the server answered, made at revision `from`. */
  lost: Schema.NullOr(Schema.Struct({ ...Sent.fields, from: Schema.String })),
  lightbox: Schema.NullOr(LightboxState),
  /** Older pages loaded ahead of `queries.page`, reset when switching chats. */
  earlier: Schema.NullOr(Earlier),
  loadingEarlier: Schema.Boolean,
  /** Notice from the latest reply when its prefix missed the provider cache. */
  cacheBreak: Schema.NullOr(Schema.String),
  restoring: Schema.Boolean,
});
export type ChatPageModel = typeof ChatPageModel.Type;

type Composed = Pick<ChatPageModel, "draft" | "picture">;

/**
 * What sending leaves in the composer: an empty box, with what it held kept
 * aside until the server answers that the message is in the chat.
 */
export const sending = (model: Composed, chat: string) => ({
  draft: "",
  notice: "",
  tray: false,
  picture: null,
  sent: { draft: model.draft, picture: model.picture, chat },
});

/**
 * What a send that left nothing in the chat gives back: the text and the
 * picture, unless the person has written or attached something since, which
 * is theirs and stays.
 */
export const restored = (model: Composed & { readonly sent: Composed | null }) => ({
  draft: model.sent !== null && model.draft === "" ? model.sent.draft : model.draft,
  picture: model.sent !== null && model.picture === null ? model.sent.picture : model.picture,
  sent: null,
});

export const chatName = (chat: string | undefined, chats: ReadonlyArray<Chats_Summary>) =>
  chat ?? chats[0]?.name;

type Props = {
  readonly owner: Owner;
  readonly chat?: string | undefined;
  readonly at?: number | undefined;
};

const openArgs = ({
  props,
  queries,
}: {
  readonly props: Props;
  readonly queries: {
    readonly chats: AsyncResult.AsyncResult<ReadonlyArray<Chats_Summary>, unknown>;
  };
}) => {
  const chat = chatName(
    props.chat,
    AsyncResult.getOrElse(queries.chats, () => []),
  );
  return chat === undefined ? undefined : { owner: props.owner, chat };
};

export const ChatPageDef = Html.component({
  name: "ChatPage",
  props: Schema.Struct({
    owner: Owner,
    chat: Schema.optional(Schema.String),
    at: Schema.optional(Schema.Number),
  }),
  model: ChatPageModel,
  message: ChatPageMessage,
  events: ChatPageEvents,
  queries: {
    chats: { query: ListChats, args: ({ props }) => ({ owner: props.owner }) },
    character: {
      query: ReadCharacter,
      args: ({ props }) => ("card" in props.owner ? { card: props.owner.card } : undefined),
    },
    personas: { query: ListPersonas, args: () => ({}) },
    media: { query: ReadExternalMedia, args: () => ({}) },
    look: { query: ReadMessageLook, args: () => ({}) },
    display: {
      query: ListDisplayScripts,
      args: ({ props }) => ("card" in props.owner ? { card: props.owner.card } : {}),
    },
    captioning: { query: ReadCaptionSettings, args: () => ({}) },
    commands: { query: ScriptCommands, args: () => ({}) },
    group: {
      query: ReadGroup,
      args: ({ props }) => ("group" in props.owner ? { group: props.owner.group } : undefined),
    },
    characters: {
      query: ListCharacters,
      args: ({ props }) => ("group" in props.owner ? {} : undefined),
    },
    page: {
      query: ReadChat,
      args: ({ props, queries }) => {
        const open = openArgs({ props, queries });
        return open === undefined
          ? undefined
          : { ...open, ...(props.at === undefined ? {} : { limit: reach }) };
      },
      onChange: () => ChatPageMessage.LoadedPage(),
    },
    remote: {
      query: RemoteReply,
      args: ({ props, queries, model }) =>
        replying(
          model.reply,
          AsyncResult.getOrElse(queries.page, () => undefined),
        )
          ? undefined
          : openArgs({ props, queries }),
    },
    prompt: {
      query: ReadPrompt,
      debounce: "400 millis",
      args: ({ props, queries, model }) => {
        const open = openArgs({ props, queries });
        const page = AsyncResult.getOrElse(queries.page, () => undefined);
        return !model.inspecting ||
          replying(model.reply, page) ||
          open === undefined ||
          page === undefined
          ? undefined
          : { ...open, revision: page.revision, text: model.draft };
      },
    },
  },
  restore: (model) => ({
    ...model,
    ...forgotten,
    reply: null,
    sent: null,
    lost: null,
    editing: null,
    deleting: null,
    swiping: null,
    searching: false,
    impersonating: false,
    renaming: null,
    confirmingChatDelete: false,
    menu: false,
    more: null,
    source: null,
    picking: false,
    lightbox: null,
    earlier: null,
    loadingEarlier: false,
    cacheBreak: null,
    restoring: false,
  }),
});

export type State = {
  readonly props: Props;
  readonly model: ChatPageModel;
  readonly queries: {
    readonly chats: AsyncResult.AsyncResult<ReadonlyArray<Chats_Summary>, unknown>;
    readonly page: AsyncResult.AsyncResult<Page, unknown>;
    readonly character: AsyncResult.AsyncResult<{ readonly chatName: string }, unknown>;
    readonly personas: AsyncResult.AsyncResult<Personas_Listed, unknown>;
  };
};

export const target = ($: State) => {
  const open = openArgs($);
  const page = orUndefined($.queries.page);
  return open === undefined || page === undefined
    ? undefined
    : { ...open, page, revision: page.revision };
};

/** `target` once its page is read, not one kept on screen while a newer page or another chat loads. */
export const settledTarget = ($: State) => {
  const { page } = $.queries;
  return AsyncResult.isSuccess(page) && !page.waiting ? target($) : undefined;
};

export const activeEditing = (editing: ChatPageModel["editing"], chat: string | undefined) =>
  editing !== null && editing.chat === chat ? editing : null;

export const activeDeleting = (deleting: ChatPageModel["deleting"], chat: string | undefined) =>
  deleting !== null && deleting.chat === chat ? deleting : null;

export const swipingNow = (
  swiping: ChatPageModel["swiping"],
  chat: string | undefined,
  page: Page | undefined,
): boolean =>
  swiping !== null &&
  chat !== undefined &&
  swiping.chat === chat &&
  (page === undefined || page.revision === swiping.from);

/**
 * Whether the page takes no new reply now: one is on screen or going into the
 * draft, or a message is being changed or swiped.
 */
export const occupied = ($: State, page: Page) => {
  const chat = openArgs($)?.chat;
  return (
    replying($.model.reply, page) ||
    $.model.impersonating ||
    activeEditing($.model.editing, chat) !== null ||
    activeDeleting($.model.deleting, chat) !== null ||
    swipingNow($.model.swiping, chat, page)
  );
};

/** The persona the user writes this chat as, whose name and face their messages carry. */
export const writerOf = ($: State) =>
  personaFor(orUndefined($.queries.personas), lockedPersona(orUndefined($.queries.page)?.header));

export const lastOf = (page: Page) => page.messages[page.messages.length - 1];

/** The reply an ask starts and the stream that brings it, or undefined when none can start now. */
export const asked = (
  $: State,
  kind: "send" | AskedKind,
  options: { readonly text: string; readonly member: string | null; readonly auto: boolean },
) => {
  const open = target($);
  if (open === undefined || occupied($, open.page)) return undefined;
  const media =
    kind === "send" && $.model.picture !== null
      ? [{ url: $.model.picture.url, type: $.model.picture.kind }]
      : [];
  const reply = started({
    kind,
    text: options.text,
    page: open.page,
    speaker: byOwner<string | null>(open.owner, {
      card: (card) => orUndefined($.queries.character)?.chatName ?? card,
      group: () => null,
    }),
    user: userNameOf(writerOf($)),
    auto: options.auto,
    media,
  });
  if (reply === undefined) return undefined;
  const stream = StreamReply.make({
    owner: open.owner,
    chat: open.chat,
    revision: open.revision,
    kind,
    text: kind === "send" ? options.text.trim() : "",
    member: options.member,
    auto: options.auto,
    media,
  });
  return { chat: open.chat, reply, stream };
};

/**
 * Asks the model to write the user's next turn into the draft without saving
 * it to the chat. Offered only in a character chat.
 */
export const clickedImpersonate = ChatPageDef.update("ClickedImpersonate", ($) => {
  const open = target($);
  if (open === undefined || !("card" in open.owner) || occupied($, open.page)) return $.model;
  return $.evolve({
    draft: "",
    notice: "",
    tray: false,
    impersonating: true,
    sent: { draft: $.model.draft, picture: null, chat: open.chat },
  }).run(
    StreamReply.make({
      owner: open.owner,
      chat: open.chat,
      revision: open.revision,
      kind: "impersonate",
      text: "",
      member: null,
      auto: false,
      media: [],
    }),
  );
});

export const growStreamed =
  (grow: (message: Message) => Message) =>
  (reply: Reply | null): Reply | null =>
    reply === null ? null : { ...reply, streamed: grow(reply.streamed) };

/** The card whose macros a caption's template reads, which a group chat has none of. */
export const cardOf = (owner: Owner) =>
  byOwner<string | null>(owner, { card: (card) => card, group: () => null });

export const openChat = (owner: Owner, chat: string, at?: number) =>
  Router.push(AppRoute, chatRoute(owner, chat, at)).pipe(Command.asNoop);

export const clickedDelete = ChatPageDef.update("ClickedDelete", ($, { index, from }) => {
  const open = target($);
  if (open === undefined || occupied($, open.page)) return $.evolve({ more: null });
  const token = Date.now();
  return $.evolve({
    deleting: { index, token, from, chat: open.chat, revision: open.revision },
    more: null,
  }).run(WaitForUndo.make({ index, token, from }));
});

export const clickedDeleteNow = ChatPageDef.update("ClickedDeleteNow", ($) => {
  const open = target($);
  const pending = $.model.deleting;
  if (open === undefined || pending === null) return $.model;
  if (open.chat !== pending.chat) return $.evolve({ deleting: null });
  return $.evolve({ deleting: null }).run(
    DeleteMessage.make({
      owner: open.owner,
      chat: pending.chat,
      revision: pending.revision,
      index: pending.index,
      from: pending.from,
    }),
  );
});

export const completedWaitForUndo = ChatPageDef.update(
  "CompletedWaitForUndo",
  ($, { index, token, from }) => {
    const open = target($);
    const pending = $.model.deleting;
    if (open === undefined || pending?.token !== token) return $.model;
    if (open.chat !== pending.chat) return $.evolve({ deleting: null });
    return $.evolve({ deleting: null }).run(
      DeleteMessage.make({
        owner: open.owner,
        chat: pending.chat,
        revision: pending.revision,
        index,
        from,
      }),
    );
  },
);

export const pickedSwipe = ChatPageDef.update("PickedSwipe", ($, { index, swipe }) => {
  const open = target($);
  if (open === undefined || occupied($, open.page)) return $.model;
  return $.evolve({
    swiping: { chat: open.chat, from: open.revision },
    notice: "",
  }).run(PickSwipe.make({ ...open, index, swipe }));
});

export const succeededSwipe = ChatPageDef.update("SucceededSwipe", ($, { revision }) => {
  const swiping = $.model.swiping;
  if (swiping === null) return $.model;
  const open = target($);
  return revision === swiping.from ||
    open === undefined ||
    open.chat !== swiping.chat ||
    open.revision !== swiping.from
    ? $.evolve({ swiping: null })
    : $.model;
});

export const failedSwipe = ChatPageDef.update("FailedSwipe", ($, { reason }) =>
  $.evolve({ swiping: null, notice: reason }),
);

/** What a page just loaded says about the swipe under way: done once the chat has moved on. */
export const settledSwipe = ($: State) => {
  const swiping = $.model.swiping;
  const open = target($);
  return swiping !== null &&
    open !== undefined &&
    (open.chat !== swiping.chat || open.revision !== swiping.from)
    ? { swiping: null }
    : {};
};

/**
 * A dropped stream does not say whether the server took the message first, so
 * a send waits in `lost` for the next page. An impersonated turn has no
 * `reply` and never reaches the chat, so its draft comes back at once.
 */
export const lostReply = ChatPageDef.update("LostReply", ($) => {
  const { reply, sent, lost } = $.model;
  const idle = { reply: null, impersonating: false };
  if (reply === null) return $.evolve({ ...restored($.model), ...idle });
  const held = sent !== null && (sent.draft.trim() !== "" || sent.picture !== null);
  return $.evolve({ ...idle, sent: null, lost: held ? { ...sent, from: reply.from } : lost });
});

/** What a page just loaded says about a lost send: given back only if the chat never moved. */
export const settledSend = ($: State) => {
  const { lost, sent } = $.model;
  const open = settledTarget($);
  if (lost === null || open?.chat !== lost.chat) return {};
  if (open.revision !== lost.from) return { lost: null };
  return {
    ...restored({ ...$.model, sent: lost }),
    sent,
    lost: null,
    notice: "Connection lost before the message could be sent.",
  };
};

/** Every side panel and the chat's menu shut, which opening one of the panels starts from. */
export const closed = {
  history: () => false,
  inspecting: () => false,
  noting: () => false,
  summarizing: () => false,
  about: () => false,
  menu: () => false,
};

/** The Escape message that shuts whichever read-only menu or side panel is open. */
export const closeOverlayKey = (
  m: Pick<ChatPageModel, "menu" | "inspecting" | "about">,
): ChatPageMessage | undefined =>
  m.menu
    ? ChatPageMessage.ClosedMenu()
    : m.inspecting
      ? ChatPageMessage.ClickedInspect()
      : m.about
        ? ChatPageMessage.ClickedAbout()
        : undefined;
