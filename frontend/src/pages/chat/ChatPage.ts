import { Command, Component, Head, Router } from "@effect/ui";
import { HtmlSubscription } from "@effect/ui/html";
import { Layer } from "effect";
import { Changes } from "../../api/Changes.ts";
import { Taverne } from "../../api/Taverne.ts";
import { ListCharacters } from "../../queries/characters/ListCharacters.ts";
import { ReadCharacter } from "../../queries/characters/ReadCharacter.ts";
import { ReadGroup } from "../../queries/characters/ReadGroup.ts";
import { ListChats } from "../../queries/chats/ListChats.ts";
import { byOwner } from "../../queries/chats/Owner.ts";
import { ReadChat } from "../../queries/chats/ReadChat.ts";
import { ReadPrompt } from "../../queries/chats/ReadPrompt.ts";
import { RemoteReply } from "../../queries/chats/RemoteReply.ts";
import { ListPersonas } from "../../queries/settings/ListPersonas.ts";
import { ListDisplayScripts } from "../../queries/settings/media/ListDisplayScripts.ts";
import { ReadExternalMedia } from "../../queries/settings/media/ReadExternalMedia.ts";
import { ReadMessageLook } from "../../queries/settings/media/ReadMessageLook.ts";
import { orUndefined } from "../../queries/tags.ts";
import { AppRoute } from "../../routes.ts";
import { ReadCaptionSettings } from "../settings/extensions/caption/queries.ts";
import {
  AllowDisplayScripts,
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
  RetryChat,
  SettleExternalMedia,
  SwitchMessageLook,
  WaitForUndo,
} from "./actions.ts";
import {
  AttachPicture,
  CaptionPicture,
  drafted,
  stillAttached,
} from "./extensions/caption/PictureRow.ts";
import { nextSwipe } from "./messages/Controls.ts";
import {
  ended,
  LoadEarlier,
  prependEarlier,
  replying,
  spokenBy,
  streaming,
  turnEnded,
} from "./messages/reply/Pending.ts";
import { StopReply, StreamReply } from "./messages/reply/Stream.ts";
import {
  asked,
  ChatPageDef,
  cardOf,
  clickedImpersonate,
  closed,
  closeOverlayKey,
  growStreamed,
  lastOf,
  openChat,
  restored,
  sending,
  target,
} from "./page/def.ts";
import { ImportChatFile } from "./page/menu/BackupPicker.ts";
import { view } from "./page/view.ts";
import { isScript, ScriptCommands } from "./script/Completion.ts";
import { composing, moving, NEEDS_A_CARD, starting, taking, typing } from "./script/composing.ts";

const swipeKey = (
  key: string,
  index: number,
  last: NonNullable<ReturnType<typeof lastOf>>,
): ChatPageMessage | undefined => {
  const at = last.swipe_id ?? 0;
  if (key === "ArrowLeft" && at > 0) return ChatPageMessage.PickedSwipe({ index, swipe: at - 1 });
  return key === "ArrowRight" ? nextSwipe(index, last) : undefined;
};

export const ChatPageNoDeps = ChatPageDef.make({
  init: () => ({
    draft: "",
    ...composing,
    reply: null,
    notice: "",
    editing: null,
    deleting: null,
    searching: false,
    history: false,
    inspecting: false,
    noting: false,
    summarizing: false,
    impersonating: false,
    about: false,
    tray: false,
    renaming: null,
    confirmingChatDelete: false,
    menu: false,
    more: null,
    source: null,
    picking: false,
    picture: null,
    sent: null,
    lightbox: null,
    earlier: null,
    loadingEarlier: false,
    cacheBreak: null,
    restoring: false,
  }),
  update: {
    UpdatedDraft: ($, { text, caret }) => $.evolve(typing(text, caret)),
    MovedCaret: ($, { at }) => $.evolve({ caret: at }),
    MovedCompletion: ($, { by }) => $.evolve(moving($.model, $.queries.commands, by)),
    TookCompletion: ($, { index }) => $.evolve(taking($.model, $.queries.commands, index)),
    ClosedCompletion: ($) => $.evolve({ completing: false }),
    EndedScript: ($) => $.evolve({ script: null }),
    FailedScript: ($, { reason }) => $.evolve({ script: null, notice: reason }),
    ComposedDraft: ($, { text }) =>
      $.evolve({ draft: text, caret: text.length, completing: false }),
    ClickedImpersonate: clickedImpersonate,
    SubmittedDraft: ($) => {
      if (isScript($.model.draft)) {
        const open = target($);
        if (open === undefined || !("card" in open.owner))
          return $.evolve({ notice: NEEDS_A_CARD });
        return $.evolve(starting($.model.draft));
      }
      const next = asked($, "send", { text: $.model.draft, member: null, auto: false });
      return next === undefined
        ? $.model
        : $.evolve({ ...sending($.model), cacheBreak: null, reply: next.reply }).run(next.stream);
    },
    AskedReply: ($, { kind }) => {
      const next = asked($, kind, { text: "", member: null, auto: false });
      return next === undefined
        ? $.model
        : $.evolve({ notice: "", cacheBreak: null, reply: next.reply }).run(next.stream);
    },
    ClickedMember: ($, { member }) => {
      const next = asked($, "send", { text: $.model.draft, member, auto: false });
      return next === undefined
        ? $.model
        : $.evolve({ ...sending($.model), cacheBreak: null, reply: next.reply }).run(next.stream);
    },
    ClickedAuto: ($) => {
      const open = target($);
      if (open === undefined) return $.model;
      if (streaming($.model.reply)) return $.evolve({ menu: false }).run(StopReply.make(open));
      const next = asked($, "send", { text: $.model.draft, member: null, auto: true });
      return next === undefined
        ? $.model
        : $.evolve({
            ...sending($.model),
            cacheBreak: null,
            menu: false,
            reply: next.reply,
          }).run(next.stream);
    },
    ClickedStop: ($) => {
      const open = target($);
      return open === undefined ? $.model : $.run(StopReply.make(open));
    },
    ClickedNewChat: ($) => $.evolve({ menu: false }).run(CreateChat.make({ owner: $.props.owner })),
    ClickedHistory: ($) => $.evolve({ ...closed, history: (on) => !on }),
    RequestedCloseHistory: ($) => $.evolve({ history: false }),
    PickedHistoryChat: ($, { chat, at }) =>
      $.evolve({ confirmingChatDelete: false, history: false }).run(
        openChat($.props.owner, chat, at ?? undefined),
      ),
    ClickedInspect: ($) => $.evolve({ ...closed, inspecting: (on) => !on }),
    ClickedNote: ($) => $.evolve({ ...closed, noting: (on) => !on }),
    RequestedCloseNote: ($) => $.evolve({ noting: false }),
    ClickedSummary: ($) => $.evolve({ ...closed, summarizing: (on) => !on }),
    ClickedAbout: ($) => $.evolve({ ...closed, about: (on) => !on }),
    ClickedTray: ($) => $.evolve({ tray: (open) => !open }),
    PickedChat: ($, { chat }) =>
      $.evolve({ confirmingChatDelete: false }).run(openChat($.props.owner, chat)),
    SavedMessage: ($) => $.evolve({ sent: null }),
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
    FinishedTurn: ($, { revision, error, cacheBreak }) =>
      $.evolve({
        reply: (reply) => (reply === null ? null : turnEnded(reply, revision)),
        notice: error ?? "",
        cacheBreak: (current) => cacheBreak ?? current,
      }),
    FinishedReply: ($, { revision, error, text, cacheBreak }) =>
      $.model.impersonating
        ? $.evolve({
            impersonating: false,
            draft: (draft) => text ?? draft,
            notice: error ?? "",
            sent: null,
          })
        : $.evolve({
            reply: (reply) => ended(reply, revision),
            notice: error ?? "",
            cacheBreak: (current) => cacheBreak ?? current,
            sent: null,
          }),
    EndedReply: ($, { error }) =>
      $.evolve({
        reply: (reply) => ended(reply, null),
        impersonating: false,
        notice: (notice) => error ?? notice,
        sent: null,
      }),
    FailedReply: ($, { reason }) =>
      $.evolve({ ...restored($.model), reply: null, impersonating: false, notice: reason }),
    LostReply: ($) => $.evolve({ reply: null, impersonating: false, sent: null }),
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
    ClickedCopy: ($, { text }) => $.evolve({ more: null }).run(CopyText.make({ text })),
    ClickedBranch: ($, { index }) => {
      const open = target($);
      if (open === undefined || $.model.deleting !== null || !("card" in open.owner))
        return $.evolve({ more: null });
      return $.evolve({ more: null }).run(BranchChat.make({ ...open, owner: open.owner, index }));
    },
    ClickedCheckpoint: ($, { index }) => {
      const open = target($);
      if (open === undefined || $.model.deleting !== null || !("card" in open.owner))
        return $.evolve({ more: null });
      return $.evolve({ more: null }).run(
        CheckpointChat.make({ ...open, owner: open.owner, index }),
      );
    },
    ChosePicture: ($, { files }) => {
      const file = files[0];
      const folder = byOwner<string>($.props.owner, {
        card: (card) => card,
        group: (group) => group,
      });
      return file === undefined
        ? $.model
        : $.evolve({ notice: "", tray: false }).run(AttachPicture.make({ folder, file }));
    },
    AttachedPicture: ($, { url, kind }) => {
      const auto = orUndefined($.queries.captioning)?.auto_mode === true;
      const attached = $.evolve({ picture: { url, kind, captioning: auto }, notice: "" });
      return auto
        ? attached.run(CaptionPicture.make({ card: cardOf($.props.owner), url }))
        : attached;
    },
    ClickedCaption: ($) => {
      const picture = $.model.picture;
      return picture === null
        ? $.model
        : $.evolve({ picture: { ...picture, captioning: true }, notice: "" }).run(
            CaptionPicture.make({ card: cardOf($.props.owner), url: picture.url }),
          );
    },
    ClickedDropPicture: ($) => $.evolve({ picture: null }),
    ReceivedCaption: ($, { url, text }) =>
      stillAttached($.model.picture?.url, url)
        ? $.evolve({
            draft: (draft) => drafted(draft, text),
            picture: (picture) => (picture === null ? null : { ...picture, captioning: false }),
          })
        : $.model,
    FailedCaption: ($, { url, reason }) =>
      stillAttached($.model.picture?.url, url)
        ? $.evolve({
            notice: reason,
            picture: (picture) => (picture === null ? null : { ...picture, captioning: false }),
          })
        : $.model,
    ClickedAllowMedia: ($) => {
      const owner = $.props.owner;
      if (!("card" in owner)) return $.model;
      return $.run(SettleExternalMedia.make({ card: owner.card, choice: "allowed" }));
    },
    ClickedMenu: ($) => $.evolve({ menu: (open) => !open }),
    ClosedMenu: ($) => $.evolve({ menu: false, confirmingChatDelete: false }),
    ToggledMore: ($, { index, open }) =>
      $.evolve({ more: (more) => (open ? index : more === index ? null : more) }),
    ClickedExport: ($) => $.evolve({ menu: false }),
    ClickedBackgrounds: ($) => $.evolve({ menu: false, picking: true }),
    ClosedBackgrounds: ($) => $.evolve({ picking: false }),
    ClickedHide: ($, { index, hidden }) => {
      const open = target($);
      return open === undefined || $.model.deleting !== null
        ? $.evolve({ more: null })
        : $.evolve({ more: null }).run(HideMessage.make({ ...open, index, hidden }));
    },
    ClickedToggleSource: ($, { index }) =>
      $.evolve({ more: null, source: (at) => (at === index ? null : index) }),
    ClickedAllowScripts: ($, { kind, api, name }) =>
      $.run(AllowDisplayScripts.make({ kind, api, name })),
    ClickedToggleLook: ($, { look }) =>
      $.evolve({ menu: false }).run(SwitchMessageLook.make({ look })),
    ClickedToggleThinking: ($, { show }) => $.run(SwitchMessageLook.make({ showThinking: show })),
    ClickedToggleInternalStates: ($, { show }) =>
      $.run(SwitchMessageLook.make({ showInternalStates: show })),
    ClickedToggleCost: ($, { show }) => $.run(SwitchMessageLook.make({ showCost: show })),
    ClickedDelete: ($, { index, from }) => {
      const open = target($);
      if (open === undefined || replying($.model.reply, open.page) || $.model.deleting !== null)
        return $.evolve({ more: null });
      const token = Date.now();
      return $.evolve({ deleting: { index, token, from }, more: null }).run(
        WaitForUndo.make({ index, token, from }),
      );
    },
    ClickedUndo: ($) => $.evolve({ deleting: null }),
    ClickedDeleteNow: ($) => {
      const open = target($);
      const pending = $.model.deleting;
      return open === undefined || pending === null
        ? $.model
        : $.evolve({ deleting: null }).run(
            DeleteMessage.make({ ...open, index: pending.index, from: pending.from }),
          );
    },
    CompletedWaitForUndo: ($, { index, token, from }) => {
      const open = target($);
      if (open === undefined || $.model.deleting?.token !== token) return $.model;
      return $.evolve({ deleting: null }).run(DeleteMessage.make({ ...open, index, from }));
    },
    ClickedSearch: ($) => $.evolve({ searching: (open) => !open, menu: false }),
    ClosedSearch: ($) => $.evolve({ searching: false }),
    PickedSwipe: ($, { index, swipe }) => {
      const open = target($);
      return open === undefined || replying($.model.reply, open.page)
        ? $.model
        : $.run(PickSwipe.make({ ...open, index, swipe }));
    },
    ChangedChat: ($) => $.model,
    OpenedChat: ($, { chat }) =>
      $.evolve({ confirmingChatDelete: false, history: false }).run(openChat($.props.owner, chat)),
    ClickedRenameChat: ($) => $.evolve({ renaming: target($)?.chat ?? null, menu: false }),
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
    ClickedInspectImage: ($, { state }) => $.evolve({ lightbox: state }),
    ClosedLightbox: ($) => $.evolve({ lightbox: null }),
    ClickedRetryLoad: ($) => $.run(RetryChat.make({})),
    ClickedLoadEarlier: ($) => {
      const open = target($);
      if (open === undefined || $.model.loadingEarlier) return $.model;
      const freshEarlier =
        $.model.earlier !== null && $.model.earlier.revision === open.page.revision
          ? $.model.earlier
          : null;
      const before = freshEarlier?.start ?? open.page.start;
      if (before <= 0) return $.model;
      return $.evolve({ loadingEarlier: true, notice: "" }).run(
        LoadEarlier.make({ owner: open.owner, chat: open.chat, before }),
      );
    },
    SucceededLoadEarlier: ($, { revision, start, messages }) =>
      $.evolve({
        loadingEarlier: false,
        earlier: (current) => prependEarlier(current, { revision, start, messages }),
      }),
    FailedLoadEarlier: ($, { reason }) => $.evolve({ loadingEarlier: false, notice: reason }),
    ClickedDismissCacheBreak: ($) => $.evolve({ cacheBreak: null }),
    ChoseChatImport: ($, { files }) => {
      const file = files[0];
      if (file === undefined || !("card" in $.props.owner)) return $.evolve({ menu: false });
      return $.evolve({ menu: false, notice: "" }).run(
        ImportChatFile.make({ card: $.props.owner.card, file }),
      );
    },
    ClickedBackups: ($) => $.evolve({ menu: false, restoring: true }),
    ClosedBackups: ($) => $.evolve({ restoring: false }),
    RestoredBackupChat: ($, { chat }) =>
      $.evolve({ restoring: false }).run(openChat($.props.owner, chat)),
  },
  subscriptions: ($) => {
    const open = target($);
    if (open === undefined) return [];
    const last = lastOf(open.page);
    const canSwipe =
      last !== undefined &&
      last.is_user !== true &&
      !replying($.model.reply, open.page) &&
      $.model.editing === null &&
      $.model.deleting === null &&
      $.model.lightbox === null &&
      !$.model.picking;
    return [
      HtmlSubscription.onDocument(
        "keydown",
        ({ key, editable, ctrl, meta, alt, defaultPrevented }) => {
          if (defaultPrevented || alt) return undefined;
          if (key === "Escape") return editable ? undefined : closeOverlayKey($.model);
          if ((ctrl || meta) && key.toLowerCase() === "f") {
            return ChatPageMessage.ClickedSearch();
          }
          if (!canSwipe || editable || ctrl || meta) return undefined;
          return swipeKey(key, open.page.total - 1, last);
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
      ReadExternalMedia.layer,
      ReadMessageLook.layer,
      ListDisplayScripts.layer,
      ReadCharacter.layer,
      ReadGroup.layer,
      ListCharacters.layer,
      ReadChat.layer,
      ReadPrompt.layer,
      ScriptCommands.layer,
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
      RetryChat.layer,
      LoadEarlier.layer,
      ImportChatFile.layer,
      RemoteReply.layer,
      SettleExternalMedia.layer,
      AllowDisplayScripts.layer,
      SwitchMessageLook.layer,
      ReadCaptionSettings.layer,
      AttachPicture.layer,
      CaptionPicture.layer,
    ).pipe(Layer.provide(Layer.merge(Taverne.layer(), Changes.layer))),
  ),
);
