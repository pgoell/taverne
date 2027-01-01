import { Command, UiSchema } from "@effect/ui";
import { Duration, Effect, Schema } from "effect";
import { Attachments_Medium, Display_SourceKind } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { LightboxState } from "../../components/lightbox/Lightbox.ts";
import { byOwner, Owner } from "../../queries/chats/Owner.ts";
import { MediaChoice } from "../../queries/settings/media/ReadExternalMedia.ts";
import {
  MessageLook,
  MessageLookChangeArgs,
  messageLookPayload,
} from "../../queries/settings/media/ReadMessageLook.ts";
import { ChatsTag, SettingsTag } from "../../queries/tags.ts";
import { Message } from "./messages/Message.ts";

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
  CalledTools: { revision: Schema.String, index: Schema.Number },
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
  FinishedTurn: {
    revision: Schema.String,
    error: Schema.NullOr(Schema.String),
    cacheBreak: Schema.NullOr(Schema.String),
  },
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
  SucceededEdit: {},
  FailedEdit: { reason: Schema.String },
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
  ClickedToggleThinking: { show: Schema.Boolean },
  ClickedToggleInternalStates: { show: Schema.Boolean },
  ClickedToggleCost: { show: Schema.Boolean },
  ClickedDelete: { index: Schema.Number, from: Schema.Boolean },
  ClickedAllowMedia: {},
  ClickedUndo: {},
  ClickedDeleteNow: {},
  CompletedWaitForUndo: { index: Schema.Number, token: Schema.Number, from: Schema.Boolean },
  ClickedSearch: {},
  ClosedSearch: {},
  PickedSwipe: { index: Schema.Number, swipe: Schema.Number },
  SucceededSwipe: { revision: Schema.String },
  FailedSwipe: { reason: Schema.String },
  LoadedPage: {},
  ChangedChat: {},
  OpenedChat: { chat: Schema.String },
  StartedFirstChat: { chat: Schema.String },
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

export const ChatPageEvents = UiSchema.TaggedEnum({
  /** The owner had no chat and now has `chat`, which this page goes on to show. */
  StartedFirstChat: { chat: Schema.String },
});

const Chat = { owner: Owner, chat: Schema.String };
const Change = { ...Chat, revision: Schema.String, index: Schema.Number };

const changed = <A, E, R>(call: Effect.Effect<A, E, R>) =>
  withReason(call).pipe(
    Effect.match({
      onSuccess: () => ChatPageMessage.ChangedChat(),
      onFailure: (reason) => ChatPageMessage.FailedChange({ reason }),
    }),
  );

const opened = <E, R>(
  call: Effect.Effect<{ readonly name: string }, E, R>,
  message: (made: { readonly chat: string }) => ChatPageMessage = ChatPageMessage.OpenedChat,
) =>
  withReason(call).pipe(
    Effect.match({
      onSuccess: ({ name }) => message({ chat: name }),
      onFailure: (reason) => ChatPageMessage.FailedChange({ reason }),
    }),
  );

export class CreateChat extends Command.Service<CreateChat>()("chat/CreateChat", {
  args: { owner: Owner, first: Schema.Boolean },
  success: ChatPageMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, first }) =>
        opened(
          byOwner<Effect.Effect<{ readonly name: string }, unknown>>(owner, {
            card: (card) => taverne.createChat(card, { payload: {} }),
            group: (group) => taverne.startGroupChat(group, undefined),
          }),
          first ? ChatPageMessage.StartedFirstChat : ChatPageMessage.OpenedChat,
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
        return withReason(
          byOwner<Effect.Effect<unknown, unknown>>(owner, {
            card: (card) => taverne.editMessage(card, chat, index, options),
            group: (group) => taverne.editGroupMessage(group, chat, index, options),
          }),
        ).pipe(
          Effect.match({
            onSuccess: () => ChatPageMessage.SucceededEdit(),
            onFailure: (reason) => ChatPageMessage.FailedEdit({ reason }),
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
        return withReason(
          byOwner<Effect.Effect<{ readonly revision: string }, unknown>>(owner, {
            card: (card) => taverne.pickSwipe(card, chat, index, options),
            group: (group) => taverne.pickGroupSwipe(group, chat, index, options),
          }),
        ).pipe(
          Effect.match({
            onSuccess: ({ revision: next }) => ChatPageMessage.SucceededSwipe({ revision: next }),
            onFailure: (reason) => ChatPageMessage.FailedSwipe({ reason }),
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

const deleteDelay = Duration.seconds(6);

export class WaitForUndo extends Command.Service<WaitForUndo>()("chat/WaitForUndo", {
  args: { index: Schema.Number, token: Schema.Number, from: Schema.Boolean },
  success: ChatPageMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.succeed(({ index, token, from }) =>
      Effect.sleep(deleteDelay).pipe(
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
    args: MessageLookChangeArgs,
    success: ChatPageMessage,
    invalidates: () => [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return (change) =>
        withReason(taverne.changeMessageLook({ payload: messageLookPayload(change) })).pipe(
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
