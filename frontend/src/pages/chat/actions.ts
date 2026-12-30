import { Command, UiSchema } from "@effect/ui";
import { Duration, Effect, Predicate, Schema, Stream } from "effect";
import {
  Attachments_Medium,
  Display_SourceKind,
  type Reply_CacheBreak,
  type Reply_GroupStreamed,
} from "../../api/generated.ts";
import { connectionLost, explain, Taverne, withReason } from "../../api/Taverne.ts";
import { LightboxState } from "../../components/lightbox/Lightbox.ts";
import { byOwner, Owner } from "../../queries/chats/Owner.ts";
import { MediaChoice } from "../../queries/settings/media/ReadExternalMedia.ts";
import { MessageLook } from "../../queries/settings/media/ReadMessageLook.ts";
import { ChatsTag, SettingsTag } from "../../queries/tags.ts";
import { Message } from "./messages/Message.ts";
import { awaitReplyFlush, paceStream, triggerReplyFlush } from "./messages/reply/pace.ts";
import { originLabel } from "./page/panels/PromptPanel.ts";

/** The replies a person asks for after the chat's last message, besides sending one. */
export const AskedKind = Schema.Literals(["regenerate", "swipe", "continue"]);
export type AskedKind = typeof AskedKind.Type;

export const ChatPageMessage = UiSchema.TaggedEnum({
  UpdatedDraft: { text: Schema.String, caret: Schema.Number },
  SubmittedDraft: {},
  MovedCaret: { at: Schema.Number },
  MovedCompletion: { by: Schema.Number },
  TookCompletion: { index: Schema.Number },
  ClosedCompletion: {},
  EndedScript: {},
  FailedScript: { reason: Schema.String },
  ComposedDraft: { text: Schema.String },
  AskedReply: { kind: AskedKind },
  ClickedImpersonate: {},
  ClickedStop: {},
  ClickedNewChat: {},
  ClickedHistory: {},
  RequestedCloseHistory: {},
  PickedHistoryChat: { chat: Schema.String, at: Schema.NullOr(Schema.Number) },
  ClickedInspect: {},
  ClickedNote: {},
  RequestedCloseNote: {},
  ClickedSummary: {},
  ClickedAbout: {},
  ClickedTray: {},
  ClickedRenameChat: {},
  UpdatedChatName: { text: Schema.String },
  SubmittedChatName: {},
  CancelledChatName: {},
  ClickedDeleteChat: {},
  DeletedChat: {},
  PickedChat: { chat: Schema.String },
  SavedMessage: { revision: Schema.String },
  ReceivedText: { text: Schema.String },
  ReceivedReasoning: { text: Schema.String },
  FinishedReply: {
    revision: Schema.String,
    error: Schema.NullOr(Schema.String),
    /** The text of an impersonated turn, which the chat does not keep. */
    text: Schema.NullOr(Schema.String),
    /** Explanation when this turn diverged from the previous cached prefix. */
    cacheBreak: Schema.NullOr(Schema.String),
  },
  ReceivedSpeaker: { member: Schema.String, name: Schema.String },
  FinishedTurn: { revision: Schema.String, error: Schema.NullOr(Schema.String) },
  EndedReply: { error: Schema.NullOr(Schema.String) },
  FailedReply: { reason: Schema.String },
  /** The reply's stream dropped while the server still writes the reply into the chat. */
  LostReply: {},
  ClickedMember: { member: Schema.String },
  ClickedAuto: {},
  ClickedEdit: { index: Schema.Number, text: Schema.String },
  UpdatedEdit: { text: Schema.String },
  SubmittedEdit: {},
  CancelledEdit: {},
  ClickedCopy: { text: Schema.String },
  ClickedBranch: { index: Schema.Number },
  ClickedCheckpoint: { index: Schema.Number },
  ToggledMore: { index: Schema.Number, open: Schema.Boolean },
  ClickedMenu: {},
  ClosedMenu: {},
  ClickedExport: {},
  ClickedBackgrounds: {},
  ClosedBackgrounds: {},
  ClickedHide: { index: Schema.Number, hidden: Schema.Boolean },
  ClickedToggleSource: { index: Schema.Number },
  ClickedAllowScripts: {
    kind: Display_SourceKind,
    api: Schema.NullOr(Schema.String),
    name: Schema.String,
  },
  ClickedToggleLook: { look: MessageLook },
  ClickedDelete: { index: Schema.Number, from: Schema.Boolean },
  ClickedAllowMedia: {},
  ClickedUndo: {},
  ClickedDeleteNow: {},
  CompletedWaitForUndo: { index: Schema.Number, token: Schema.Number, from: Schema.Boolean },
  ClickedSearch: {},
  ClosedSearch: {},
  PickedSwipe: { index: Schema.Number, swipe: Schema.Number },
  ChangedChat: {},
  OpenedChat: { chat: Schema.String },
  FailedChange: { reason: Schema.String },
  ChosePicture: { files: Schema.Array(Schema.instanceOf(File)) },
  AttachedPicture: { url: Schema.String, kind: Attachments_Medium },
  ClickedCaption: {},
  ClickedDropPicture: {},
  ReceivedCaption: { url: Schema.String, text: Schema.String },
  FailedCaption: { url: Schema.NullOr(Schema.String), reason: Schema.String },
  ClickedInspectImage: { state: LightboxState },
  ClosedLightbox: {},
  ClickedRetryLoad: {},
  ClickedLoadEarlier: {},
  SucceededLoadEarlier: {
    revision: Schema.String,
    start: Schema.Number,
    messages: Schema.Array(Message),
  },
  FailedLoadEarlier: { reason: Schema.String },
  ClickedDismissCacheBreak: {},
  ChoseChatImport: { files: Schema.Array(Schema.instanceOf(File)) },
  ClickedBackups: {},
  ClosedBackups: {},
  RestoredBackupChat: { chat: Schema.String },
});
export type ChatPageMessage = typeof ChatPageMessage.Type;

const formatCacheBreak = (found: Reply_CacheBreak | null | undefined): string | null => {
  if (found === null || found === undefined) return null;
  const was = originLabel(found.was);
  const now =
    found.now === null || found.now === undefined ? "prompt ended earlier" : originLabel(found.now);
  return was === now
    ? `Prompt cache missed at section #${found.at + 1} (${was} changed).`
    : `Prompt cache missed at section #${found.at + 1} (was ${was}, now ${now}).`;
};

const toMessage =
  (group: boolean, auto: boolean) =>
  (data: Reply_GroupStreamed): ChatPageMessage | undefined => {
    switch (data.type) {
      case "saved":
        return ChatPageMessage.SavedMessage({ revision: data.revision });
      case "text":
        return ChatPageMessage.ReceivedText({ text: data.text });
      case "reasoning":
        return ChatPageMessage.ReceivedReasoning({ text: data.text });
      case "done": {
        const ended = { revision: data.revision, error: data.error?.message ?? null };
        return group
          ? ChatPageMessage.FinishedTurn(ended)
          : ChatPageMessage.FinishedReply({
              ...ended,
              text: data.text ?? null,
              cacheBreak: formatCacheBreak(data.cache_break),
            });
      }
      case "speaker":
        return ChatPageMessage.ReceivedSpeaker({ member: data.member, name: data.name });
      case "round":
        return auto
          ? undefined
          : ChatPageMessage.FinishedReply({
              revision: data.revision,
              error: null,
              text: null,
              cacheBreak: null,
            });
      case "failed":
        return ChatPageMessage.EndedReply({ error: data.message });
      default:
        return undefined;
    }
  };

const Chat = { owner: Owner, chat: Schema.String };
const Change = { ...Chat, revision: Schema.String, index: Schema.Number };

const changed = <A, E, R>(call: Effect.Effect<A, E, R>) =>
  withReason(call).pipe(
    Effect.match({
      onSuccess: () => ChatPageMessage.ChangedChat(),
      onFailure: (reason) => ChatPageMessage.FailedChange({ reason }),
    }),
  );

const opened = <E, R>(call: Effect.Effect<{ readonly name: string }, E, R>) =>
  withReason(call).pipe(
    Effect.match({
      onSuccess: ({ name }) => ChatPageMessage.OpenedChat({ chat: name }),
      onFailure: (reason) => ChatPageMessage.FailedChange({ reason }),
    }),
  );

const replyStreamKey = (owner: Owner, chat: string) =>
  byOwner(owner, {
    card: (card) => `card:${card}:${chat}`,
    group: (group) => `group:${group}:${chat}`,
  });

const flushesPacing = (message: ChatPageMessage): boolean => {
  switch (message._tag) {
    case "FailedReply":
    case "LostReply":
      return true;
    case "FinishedReply":
    case "FinishedTurn":
    case "EndedReply":
      return message.error !== null;
    default:
      return false;
  }
};

export class StreamReply extends Command.Service<StreamReply>()("chat/StreamReply", {
  args: {
    ...Chat,
    revision: Schema.String,
    kind: Schema.Literals(["send", "regenerate", "swipe", "continue", "impersonate"]),
    text: Schema.String,
    member: Schema.NullOr(Schema.String),
    auto: Schema.Boolean,
    media: Schema.Array(Schema.Struct({ url: Schema.String, type: Attachments_Medium })),
  },
  success: ChatPageMessage,
  stream: true,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, revision, kind, text, member, auto, media }) => {
        const sent = { revision, kind, text, attachments: { media } };
        const raw = byOwner<Stream.Stream<{ readonly data: Reply_GroupStreamed }, unknown>>(owner, {
          card: (card) => taverne.replySse(card, chat, { payload: sent }),
          group: (group) =>
            taverne.groupReplySse(group, chat, {
              payload: { ...sent, auto, ...(member === null ? {} : { member }) },
            }),
        }).pipe(
          Stream.map(({ data }) => toMessage("group" in owner, auto)(data)),
          Stream.filter(Predicate.isNotUndefined),
          Stream.concat(Stream.make(ChatPageMessage.EndedReply({ error: null }))),
          Stream.catch(
            (failure): Stream.Stream<ChatPageMessage> =>
              connectionLost(failure)
                ? Stream.make(ChatPageMessage.LostReply())
                : Stream.fromEffect(
                    Effect.map(explain(failure), (reason) =>
                      ChatPageMessage.FailedReply({ reason }),
                    ),
                  ),
          ),
        );
        return paceStream(raw, {
          textOf: (message) => (message._tag === "ReceivedText" ? message.text : undefined),
          makeText: (chunk) => ChatPageMessage.ReceivedText({ text: chunk }),
          immediate: (message) => message._tag === "SavedMessage",
          flushOn: flushesPacing,
          flush: awaitReplyFlush(replyStreamKey(owner, chat)),
        });
      };
    }),
  );
}

export class StopReply extends Command.Service<StopReply>()("chat/StopReply", { args: Chat }) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat }) =>
        Effect.sync(() => {
          triggerReplyFlush(replyStreamKey(owner, chat));
        }).pipe(
          Effect.andThen(
            byOwner<Effect.Effect<void, unknown>>(owner, {
              card: (card) => taverne.stopReply(card, chat, undefined),
              group: (group) => taverne.stopGroupReply(group, chat, undefined),
            }).pipe(Effect.ignore),
          ),
        );
    }),
  );
}

export class CreateChat extends Command.Service<CreateChat>()("chat/CreateChat", {
  args: { owner: Owner },
  success: ChatPageMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner }) =>
        opened(
          byOwner<Effect.Effect<{ readonly name: string }, unknown>>(owner, {
            card: (card) => taverne.createChat(card, { payload: {} }),
            group: (group) => taverne.startGroupChat(group, undefined),
          }),
        );
    }),
  );
}

export class BranchChat extends Command.Service<BranchChat>()("chat/BranchChat", {
  args: { ...Change, owner: Schema.Struct({ card: Schema.String }) },
  success: ChatPageMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, revision, index }) =>
        opened(taverne.branchChat(owner.card, chat, index, { payload: { revision } }));
    }),
  );
}

/** Only a character's chat: the server checkpoints no group chat. */
export class CheckpointChat extends Command.Service<CheckpointChat>()("chat/CheckpointChat", {
  args: { ...Change, owner: Schema.Struct({ card: Schema.String }) },
  success: ChatPageMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, revision, index }) =>
        opened(taverne.checkpointChat(owner.card, chat, index, { payload: { revision } }));
    }),
  );
}

export class EditMessage extends Command.Service<EditMessage>()("chat/EditMessage", {
  args: { ...Change, text: Schema.String },
  success: ChatPageMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, revision, index, text }) => {
        const options = { payload: { revision, text } };
        return changed(
          byOwner<Effect.Effect<unknown, unknown>>(owner, {
            card: (card) => taverne.editMessage(card, chat, index, options),
            group: (group) => taverne.editGroupMessage(group, chat, index, options),
          }),
        );
      };
    }),
  );
}

export class HideMessage extends Command.Service<HideMessage>()("chat/HideMessage", {
  args: { ...Change, hidden: Schema.Boolean },
  success: ChatPageMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, revision, index, hidden }) => {
        const options = { payload: { revision, hidden } };
        return changed(
          byOwner<Effect.Effect<unknown, unknown>>(owner, {
            card: (card) => taverne.hideMessage(card, chat, index, options),
            group: (group) => taverne.hideGroupMessage(group, chat, index, options),
          }),
        );
      };
    }),
  );
}

export class DeleteMessage extends Command.Service<DeleteMessage>()("chat/DeleteMessage", {
  args: { ...Change, from: Schema.Boolean },
  success: ChatPageMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, revision, index, from }) => {
        const options = { params: { revision, ...(from ? { from: true } : {}) } };
        return changed(
          byOwner<Effect.Effect<unknown, unknown>>(owner, {
            card: (card) => taverne.deleteMessage(card, chat, index, options),
            group: (group) => taverne.deleteGroupMessage(group, chat, index, options),
          }),
        );
      };
    }),
  );
}

export class PickSwipe extends Command.Service<PickSwipe>()("chat/PickSwipe", {
  args: { ...Change, swipe: Schema.Number },
  success: ChatPageMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, revision, index, swipe }) => {
        const options = { payload: { revision, swipe } };
        return changed(
          byOwner<Effect.Effect<unknown, unknown>>(owner, {
            card: (card) => taverne.pickSwipe(card, chat, index, options),
            group: (group) => taverne.pickGroupSwipe(group, chat, index, options),
          }),
        );
      };
    }),
  );
}

export class RenameChat extends Command.Service<RenameChat>()("chat/RenameChat", {
  args: { ...Chat, revision: Schema.String, name: Schema.String },
  success: ChatPageMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, revision, name }) =>
        opened(
          byOwner<Effect.Effect<{ readonly name: string }, unknown>>(owner, {
            card: (card) => taverne.renameChat(card, chat, { payload: { name, revision } }),
            group: (group) => taverne.renameGroupChat(group, chat, { payload: { name } }),
          }),
        );
    }),
  );
}

export class DeleteChat extends Command.Service<DeleteChat>()("chat/DeleteChat", {
  args: { ...Chat, revision: Schema.String },
  success: ChatPageMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, revision }) =>
        withReason(
          byOwner<Effect.Effect<unknown, unknown>>(owner, {
            card: (card) => taverne.deleteChat(card, chat, { params: { revision } }),
            group: (group) => taverne.deleteGroupChat(group, chat, undefined),
          }),
        ).pipe(
          Effect.match({
            onSuccess: () => ChatPageMessage.DeletedChat(),
            onFailure: (reason) => ChatPageMessage.FailedChange({ reason }),
          }),
        );
    }),
  );
}

/** How long a deleted message waits, still undoable, before the server drops it. */
export const undoWindow = Duration.seconds(6);

export class WaitForUndo extends Command.Service<WaitForUndo>()("chat/WaitForUndo", {
  args: { index: Schema.Number, token: Schema.Number, from: Schema.Boolean },
  success: ChatPageMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.succeed(({ index, token, from }) =>
      Effect.sleep(undoWindow).pipe(
        Effect.as(ChatPageMessage.CompletedWaitForUndo({ index, token, from })),
      ),
    ),
  );
}

export class SettleExternalMedia extends Command.Service<SettleExternalMedia>()(
  "chat/SettleExternalMedia",
  {
    args: { card: Schema.String, choice: MediaChoice },
    success: ChatPageMessage,
    invalidates: () => [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, choice }) =>
        withReason(taverne.settleExternalMedia(card, { payload: { choice } })).pipe(
          Effect.match({
            onSuccess: () => ChatPageMessage.ChangedChat(),
            onFailure: (reason) => ChatPageMessage.FailedChange({ reason }),
          }),
        );
    }),
  );
}

export class AllowDisplayScripts extends Command.Service<AllowDisplayScripts>()(
  "chat/AllowDisplayScripts",
  {
    args: {
      kind: Display_SourceKind,
      api: Schema.NullOr(Schema.String),
      name: Schema.String,
    },
    success: ChatPageMessage,
    invalidates: () => [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ kind, api, name }) =>
        withReason(
          taverne.setRegexAllowed({
            payload: { kind, name, allowed: true, ...(api === null ? {} : { api }) },
          }),
        ).pipe(
          Effect.match({
            onSuccess: () => ChatPageMessage.ChangedChat(),
            onFailure: (reason) => ChatPageMessage.FailedChange({ reason }),
          }),
        );
    }),
  );
}

export class SwitchMessageLook extends Command.Service<SwitchMessageLook>()(
  "chat/SwitchMessageLook",
  {
    args: { look: MessageLook },
    success: ChatPageMessage,
    invalidates: () => [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ look }) =>
        withReason(taverne.changeMessageLook({ payload: { look } })).pipe(
          Effect.match({
            onSuccess: () => ChatPageMessage.ChangedChat(),
            onFailure: (reason) => ChatPageMessage.FailedChange({ reason }),
          }),
        );
    }),
  );
}

export class CopyText extends Command.Service<CopyText>()("chat/CopyText", {
  args: { text: Schema.String },
}) {
  static readonly layer = this.toLayer(
    Effect.succeed(({ text }) =>
      Effect.tryPromise(() => navigator.clipboard.writeText(text)).pipe(Effect.ignore),
    ),
  );
}

/** Retries reading the current chat and its list after a transient failure. */
export class RetryChat extends Command.Service<RetryChat>()("chat/RetryChat", {
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(() => Effect.void);
}
