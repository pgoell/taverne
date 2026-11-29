import { Command, Component, Head, Router } from "@effect/ui";
import { Html, HtmlSubscription } from "@effect/ui/html";
import { Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Changes } from "../../api/Changes.ts";
import type { Chats_Summary, Personas_Listed } from "../../api/generated.ts";
import { Taverne } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { glass } from "../../components/ui/glass.ts";
import { ListCharacters } from "../../queries/characters/ListCharacters.ts";
import { type Character, ReadCharacter } from "../../queries/characters/ReadCharacter.ts";
import { ListChats } from "../../queries/chats/ListChats.ts";
import { byOwner, Owner } from "../../queries/chats/Owner.ts";
import { ReadChat } from "../../queries/chats/ReadChat.ts";
import { ReadPrompt } from "../../queries/chats/ReadPrompt.ts";
import { RemoteReply } from "../../queries/chats/RemoteReply.ts";
import type { Group } from "../../queries/groups/ListGroups.ts";
import { ReadGroup } from "../../queries/groups/ReadGroup.ts";
import { ListPersonas } from "../../queries/settings/ListPersonas.ts";
import { AppRoute, chatRoute } from "../../routes.ts";
import {
  type AskedKind,
  BranchChat,
  ChatPageMessage,
  CheckpointChat,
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
import { ChatBackground } from "./menu/BackgroundPicker.ts";
import { lockedBackground } from "./menu/background.ts";
import { ChatMenu } from "./menu/ChatMenu.ts";
import { type Controls, nextSwipe, type Shown } from "./messages/Controls.ts";
import type { Message, ChatPage as Page } from "./messages/Message.ts";
import { MessageList } from "./messages/MessageView.ts";
import {
  ended,
  Reply,
  replying,
  shownMessages,
  spokenBy,
  started,
  streaming,
  turnEnded,
  withRemote,
} from "./messages/Pending.ts";
import { UndoBar } from "./messages/UndoBar.ts";
import { castOf, type Member, MemberStrip } from "./panels/MembersPanel.ts";
import { SidePanel } from "./panels/SidePanel.ts";
import { lockedPersona, personaFor, personaNameOf } from "./persona/Persona.ts";

const orUndefined = <A, E>(result: AsyncResult.AsyncResult<A, E>): A | undefined =>
  AsyncResult.getOrElse(result, () => undefined);

/** How far back a chat opened on one message reads, the most a page may hold. */
const reach = 1000;

const ChatPageModel = Schema.Struct({
  draft: Schema.String,
  reply: Schema.NullOr(Reply),
  notice: Schema.String,
  editing: Schema.NullOr(Schema.Struct({ index: Schema.Number, text: Schema.String })),
  deleting: Schema.NullOr(Schema.Struct({ index: Schema.Number, token: Schema.Number })),
  inspecting: Schema.Boolean,
  noting: Schema.Boolean,
  /** Whether a reply is streaming into the draft instead of into the chat. `reply` stays null. */
  impersonating: Schema.Boolean,
  about: Schema.Boolean,
  renaming: Schema.NullOr(Schema.String),
  confirmingChatDelete: Schema.Boolean,
  menu: Schema.Boolean,
  picking: Schema.Boolean,
});
type ChatPageModel = typeof ChatPageModel.Type;

const chatName = (chat: string | undefined, chats: ReadonlyArray<Chats_Summary>) =>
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

const ChatPageDef = Html.component({
  name: "ChatPage",
  props: Schema.Struct({
    owner: Owner,
    chat: Schema.optional(Schema.String),
    at: Schema.optional(Schema.Number),
  }),
  model: ChatPageModel,
  message: ChatPageMessage,
  queries: {
    chats: { query: ListChats, args: ({ props }) => ({ owner: props.owner }) },
    character: {
      query: ReadCharacter,
      args: ({ props }) => ("card" in props.owner ? { card: props.owner.card } : undefined),
    },
    personas: { query: ListPersonas, args: () => ({}) },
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
    },
    remote: { query: RemoteReply, args: openArgs },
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
    reply: null,
    editing: null,
    deleting: null,
    impersonating: false,
    renaming: null,
    confirmingChatDelete: false,
    menu: false,
    picking: false,
  }),
});

type State = {
  readonly props: Props;
  readonly model: ChatPageModel;
  readonly queries: {
    readonly chats: AsyncResult.AsyncResult<ReadonlyArray<Chats_Summary>, unknown>;
    readonly page: AsyncResult.AsyncResult<Page, unknown>;
    readonly character: AsyncResult.AsyncResult<{ readonly name: string }, unknown>;
    readonly personas: AsyncResult.AsyncResult<Personas_Listed, unknown>;
  };
};

/** The open chat and the page of it on screen, once both are known. */
const target = ($: State) => {
  const open = openArgs($);
  const page = orUndefined($.queries.page);
  return open === undefined || page === undefined
    ? undefined
    : { ...open, page, revision: page.revision };
};

/**
 * Whether the page takes no new reply now: one is on screen or going into the
 * draft, or a message is being changed.
 */
const occupied = ($: State, page: Page) =>
  replying($.model.reply, page) ||
  $.model.impersonating ||
  $.model.editing !== null ||
  $.model.deleting !== null;

/** The persona the user writes this chat as, whose name and face their messages carry. */
const writerOf = ($: State) =>
  personaFor(orUndefined($.queries.personas), lockedPersona(orUndefined($.queries.page)?.header));

/** The reply an ask starts and the stream that brings it, or undefined when none can start now. */
const asked = (
  $: State,
  kind: "send" | AskedKind,
  options: { readonly text: string; readonly member: string | null; readonly auto: boolean },
) => {
  const open = target($);
  if (open === undefined || occupied($, open.page)) return undefined;
  const reply = started({
    kind,
    text: options.text,
    page: open.page,
    speaker: byOwner<string | null>(open.owner, {
      card: (card) => orUndefined($.queries.character)?.name ?? card,
      group: () => null,
    }),
    user: personaNameOf(writerOf($)),
    auto: options.auto,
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
  });
  return { reply, stream };
};

const lastOf = (page: Page) => page.messages[page.messages.length - 1];

/**
 * Asks the model to write the user's next turn. The chat keeps none of it, so
 * the text streams into the draft for the user to change and send. A group
 * writes none, which is why only a character's chat offers it.
 */
const clickedImpersonate = ChatPageDef.update("ClickedImpersonate", ($) => {
  const open = target($);
  if (open === undefined || !("card" in open.owner) || occupied($, open.page)) return $.model;
  return $.evolve({ draft: "", notice: "", impersonating: true }).run(
    StreamReply.make({
      owner: open.owner,
      chat: open.chat,
      revision: open.revision,
      kind: "impersonate",
      text: "",
      member: null,
      auto: false,
    }),
  );
});

const growStreamed =
  (grow: (message: Message) => Message) =>
  (reply: Reply | null): Reply | null =>
    reply === null ? null : { ...reply, streamed: grow(reply.streamed) };

const controlsOf = (model: ChatPageModel, page: Page | undefined, forks: boolean): Controls => ({
  busy: replying(model.reply, page) || model.deleting !== null,
  last: (page?.total ?? 0) - 1,
  editing: model.editing,
  forks,
});

type ViewH = Parameters<Parameters<typeof ChatPageDef.fragment>[0]>[0];

/** Who the chat is with: its name, the portrait its messages fall back on, and a group's cast. */
interface Who {
  readonly name: string;
  readonly portrait: string | undefined;
  readonly pictures: ReadonlyArray<string>;
  readonly character: Character | undefined;
  readonly group: Group | undefined;
  readonly cast: ReadonlyArray<Member>;
}

const whoOf = (h: ViewH): Who => {
  const owner = h.props.owner;
  const character = orUndefined(h.queries.character);
  const group = orUndefined(h.queries.group);
  const cast = castOf(
    group,
    AsyncResult.getOrElse(h.queries.characters, () => []),
  );
  return byOwner<Who>(owner, {
    card: (card) => ({
      name: character?.name ?? card,
      portrait: card,
      pictures: [card],
      character,
      group: undefined,
      cast,
    }),
    group: (id) => ({
      name: group?.name ?? id,
      portrait: undefined,
      pictures: cast.map((member) => member.card),
      character: undefined,
      group,
      cast,
    }),
  });
};

const Body = (
  h: ViewH,
  chat: string | undefined,
  shown: ReadonlyArray<Shown>,
  drawn: Parameters<typeof MessageList>[2],
) => {
  if (AsyncResult.isFailure(h.queries.page) || AsyncResult.isFailure(h.queries.chats))
    return h.p
      .class(cn("m-auto text-destructive"))
      .attr("role", "alert")
      .children("This chat could not be read.");
  if (AsyncResult.isSuccess(h.queries.chats) && chat === undefined) return NoChats(h);
  return MessageList(h, shown, drawn);
};

type Writing = Pick<Parameters<typeof Composer>[1], "persona" | "impersonating">;

/**
 * What the composer offers besides the box: the chat to lock a persona to, and
 * whether a turn can be written into the draft. A group's chat offers neither,
 * since no route locks its persona and the server impersonates in no group.
 */
const writtenIn = (
  owner: Owner,
  chat: string | undefined,
  locked: string | null,
  impersonating: boolean,
): Writing =>
  byOwner<Writing>(owner, {
    card: (card) => ({
      persona: chat === undefined ? undefined : { card, chat, locked },
      impersonating,
    }),
    group: () => ({ persona: undefined, impersonating: null }),
  });

const view = ChatPageDef.fragment((h, model: ChatPageModel) => {
  const chats = AsyncResult.getOrElse(h.queries.chats, () => []);
  const chat = chatName(h.props.chat, chats);
  const page = orUndefined(h.queries.page);
  const who = whoOf(h);
  const total = page?.total ?? 0;
  const busy = replying(model.reply, page);
  const shown = withRemote(
    shownMessages(page, model.reply, model.deleting?.index ?? null),
    page,
    busy ? null : (orUndefined(h.queries.remote) ?? null),
  );
  const ready = page !== undefined && model.deleting === null;
  const locked = lockedPersona(page?.header);
  const persona = personaFor(orUndefined(h.queries.personas), locked);
  const background = lockedBackground(page?.header);
  const card = byOwner<string | undefined>(h.props.owner, {
    card: (card) => card,
    group: () => undefined,
  });
  return h.div.class(cn("flex min-w-0 flex-1 gap-3")).children(
    ...(card === undefined
      ? []
      : ChatBackground(h, { card, chat, locked: background, picking: model.picking })),
    h.main.class(cn(glass, "relative flex min-w-0 flex-1 flex-col overflow-hidden")).children(
      Header(h, {
        pictures: who.pictures,
        name: who.name,
        edit: AppRoute.print(
          byOwner<AppRoute>(h.props.owner, {
            card: (card) => AppRoute.Character({ params: { card } }),
            group: (group) => AppRoute.Group({ params: { group } }),
          }),
        ),
        chat,
        chats,
        total,
        inspecting: model.inspecting,
        noting: model.noting,
        about: model.about,
        renaming: model.renaming,
        confirmingDelete: model.confirmingChatDelete,
        menu: card === undefined ? null : model.menu,
        auto:
          who.portrait === undefined ? streaming(model.reply) && model.reply?.auto === true : null,
      }),
      Body(h, chat, shown, {
        portrait: who.portrait,
        controls: controlsOf(model, page, card !== undefined),
        persona,
        at: h.props.at,
        draft: model.draft,
      }),
      model.deleting !== null && UndoBar(h),
      model.notice !== "" &&
        h.p
          .class(
            cn("mx-2 mb-2 rounded-md bg-destructive/15 px-3 py-2 text-sm text-destructive sm:mx-5"),
          )
          .attr("role", "alert")
          .children(model.notice),
      who.group !== undefined && MemberStrip(h, who.cast, ready && !busy),
      Composer(h, {
        ...writtenIn(h.props.owner, chat, locked, model.impersonating),
        name: who.name,
        draft: model.draft,
        streaming: streaming(model.reply),
        ready,
      }),
      card !== undefined && ChatMenu(h, { card, chat, open: model.menu }),
    ),
    SidePanel(h, {
      card: who.portrait,
      owner: h.props.owner,
      chat,
      page,
      character: who.character,
      group: who.group,
      cast: who.cast,
      messages: total,
      inspecting: model.inspecting,
      noting: model.noting,
      about: model.about,
      ready: ready && !busy,
      prompt: h.queries.prompt,
    }),
  );
});

const openChat = (owner: Owner, chat: string) =>
  Router.push(AppRoute, chatRoute(owner, chat)).pipe(Command.asNoop);

/**
 * A chat with one character or a group: its messages on Echo cards, each
 * with its speaker's portrait, the composer, and the character or the
 * group's members beside them.
 */
export const ChatPageNoDeps = ChatPageDef.make({
  init: () => ({
    draft: "",
    reply: null,
    notice: "",
    editing: null,
    deleting: null,
    inspecting: false,
    noting: false,
    impersonating: false,
    about: false,
    renaming: null,
    confirmingChatDelete: false,
    menu: false,
    picking: false,
  }),
  update: {
    UpdatedDraft: ($, { text }) => $.evolve({ draft: text }),
    ClickedImpersonate: clickedImpersonate,
    SubmittedDraft: ($) => {
      const next = asked($, "send", { text: $.model.draft, member: null, auto: false });
      return next === undefined
        ? $.model
        : $.evolve({ draft: "", notice: "", reply: next.reply }).run(next.stream);
    },
    AskedReply: ($, { kind }) => {
      const next = asked($, kind, { text: "", member: null, auto: false });
      return next === undefined
        ? $.model
        : $.evolve({ notice: "", reply: next.reply }).run(next.stream);
    },
    ClickedMember: ($, { member }) => {
      const next = asked($, "send", { text: $.model.draft, member, auto: false });
      return next === undefined
        ? $.model
        : $.evolve({ draft: "", notice: "", reply: next.reply }).run(next.stream);
    },
    ClickedAuto: ($) => {
      const open = target($);
      if (open === undefined) return $.model;
      if (streaming($.model.reply)) return $.run(StopReply.make(open));
      const next = asked($, "send", { text: $.model.draft, member: null, auto: true });
      return next === undefined
        ? $.model
        : $.evolve({ draft: "", notice: "", reply: next.reply }).run(next.stream);
    },
    ClickedStop: ($) => {
      const open = target($);
      return open === undefined ? $.model : $.run(StopReply.make(open));
    },
    ClickedNewChat: ($) => $.run(CreateChat.make({ owner: $.props.owner })),
    ClickedInspect: ($) =>
      $.evolve({ inspecting: (on) => !on, noting: () => false, about: () => false }),
    ClickedNote: ($) =>
      $.evolve({ noting: (on) => !on, inspecting: () => false, about: () => false }),
    RequestedCloseNote: ($) => $.evolve({ noting: false }),
    ClickedAbout: ($) =>
      $.evolve({ about: (on) => !on, inspecting: () => false, noting: () => false }),
    PickedChat: ($, { chat }) =>
      $.evolve({ confirmingChatDelete: false }).run(openChat($.props.owner, chat)),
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
    ReceivedSpeaker: ($, { member, name }) =>
      $.evolve({ reply: (reply) => (reply === null ? null : spokenBy(reply, member, name)) }),
    FinishedTurn: ($, { revision, error }) =>
      $.evolve({
        reply: (reply) => (reply === null ? null : turnEnded(reply, revision)),
        notice: error ?? "",
      }),
    FinishedReply: ($, { revision, error, text }) =>
      $.model.impersonating
        ? $.evolve({ impersonating: false, draft: (draft) => text ?? draft, notice: error ?? "" })
        : $.evolve({ reply: (reply) => ended(reply, revision), notice: error ?? "" }),
    EndedReply: ($, { error }) =>
      $.evolve({
        reply: (reply) => ended(reply, null),
        impersonating: false,
        notice: (notice) => error ?? notice,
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
      if (open === undefined || $.model.deleting !== null || !("card" in open.owner))
        return $.model;
      return $.run(BranchChat.make({ ...open, owner: open.owner, index }));
    },
    ClickedCheckpoint: ($, { index }) => {
      const open = target($);
      if (open === undefined || $.model.deleting !== null || !("card" in open.owner))
        return $.model;
      return $.run(CheckpointChat.make({ ...open, owner: open.owner, index }));
    },
    ClickedMenu: ($) => $.evolve({ menu: (open) => !open }),
    ClosedMenu: ($) => $.evolve({ menu: false }),
    ClickedExport: ($) => $.evolve({ menu: false }),
    ClickedBackgrounds: ($) => $.evolve({ menu: false, picking: true }),
    ClosedBackgrounds: ($) => $.evolve({ picking: false }),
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
      $.evolve({ confirmingChatDelete: false }).run(openChat($.props.owner, chat)),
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
        Router.push(
          AppRoute,
          byOwner<AppRoute>($.props.owner, {
            card: (card) => AppRoute.Chat({ params: { card }, search: {} }),
            group: (group) => AppRoute.GroupChat({ params: { group }, search: {} }),
          }),
        ).pipe(Command.asNoop),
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
        !$.model.picking &&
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
  head: ({ props }) => [
    Head.title(byOwner(props.owner, { card: (card) => card, group: () => "Group chat" })),
  ],
  view,
});

export const ChatPage = ChatPageNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ListChats.layer,
      ListPersonas.layer,
      ReadCharacter.layer,
      ReadGroup.layer,
      ListCharacters.layer,
      ReadChat.layer,
      ReadPrompt.layer,
      StreamReply.layer,
      StopReply.layer,
      CreateChat.layer,
      BranchChat.layer,
      CheckpointChat.layer,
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
