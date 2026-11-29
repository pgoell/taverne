import { Command, UiSchema } from "@effect/ui";
import { Duration, Effect, Predicate, Schema, Stream } from "effect";
import type { Reply_Streamed } from "../../api/generated.ts";
import { explain, Taverne, withReason } from "../../api/Taverne.ts";
import { MediaChoice } from "../../queries/settings/ReadExternalMedia.ts";
import { ChatsTag, SettingsTag } from "../../queries/tags.ts";

/** The replies a person asks for after the chat's last message, besides sending one. */
export const AskedKind = Schema.Literals(["regenerate", "swipe", "continue"]);
export type AskedKind = typeof AskedKind.Type;

export const ChatPageMessage = UiSchema.TaggedEnum({
  UpdatedDraft: { text: Schema.String },
  SubmittedDraft: {},
  AskedReply: { kind: AskedKind },
  ClickedStop: {},
  ClickedNewChat: {},
  ClickedInspect: {},
  ClickedAbout: {},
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
  FinishedReply: { revision: Schema.String, error: Schema.NullOr(Schema.String) },
  FailedReply: { reason: Schema.String },
  ClickedEdit: { index: Schema.Number, text: Schema.String },
  UpdatedEdit: { text: Schema.String },
  SubmittedEdit: {},
  CancelledEdit: {},
  ClickedCopy: { text: Schema.String },
  ClickedBranch: { index: Schema.Number },
  ClickedHide: { index: Schema.Number, hidden: Schema.Boolean },
  ClickedDelete: { index: Schema.Number },
  ClickedAllowMedia: {},
  ClickedUndo: {},
  ClickedDeleteNow: {},
  CompletedWaitForUndo: { index: Schema.Number, token: Schema.Number },
  PickedSwipe: { index: Schema.Number, swipe: Schema.Number },
  ChangedChat: {},
  OpenedChat: { chat: Schema.String },
  FailedChange: { reason: Schema.String },
});
export type ChatPageMessage = typeof ChatPageMessage.Type;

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

const Chat = { card: Schema.String, chat: Schema.String };
const Change = { ...Chat, revision: Schema.String, index: Schema.Number };

const changed = <A, E, R>(call: Effect.Effect<A, E, R>) =>
  withReason(call).pipe(
    Effect.match({
      onSuccess: () => ChatPageMessage.ChangedChat(),
      onFailure: (reason) => ChatPageMessage.FailedChange({ reason }),
    }),
  );

export class StreamReply extends Command.Service<StreamReply>()("chat/StreamReply", {
  args: {
    ...Chat,
    revision: Schema.String,
    kind: Schema.Literals(["send", "regenerate", "swipe", "continue"]),
    text: Schema.String,
  },
  success: ChatPageMessage,
  stream: true,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, revision, kind, text }) =>
        taverne.replySse(card, chat, { payload: { revision, kind, text } }).pipe(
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

export class StopReply extends Command.Service<StopReply>()("chat/StopReply", { args: Chat }) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat }) => taverne.stopReply(card, chat, undefined).pipe(Effect.ignore);
    }),
  );
}

export class CreateChat extends Command.Service<CreateChat>()("chat/CreateChat", {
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
            onSuccess: ({ name }) => ChatPageMessage.OpenedChat({ chat: name }),
            onFailure: (reason) => ChatPageMessage.FailedChange({ reason }),
          }),
        );
    }),
  );
}

export class BranchChat extends Command.Service<BranchChat>()("chat/BranchChat", {
  args: Change,
  success: ChatPageMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, revision, index }) =>
        withReason(taverne.branchChat(card, chat, index, { payload: { revision } })).pipe(
          Effect.match({
            onSuccess: ({ name }) => ChatPageMessage.OpenedChat({ chat: name }),
            onFailure: (reason) => ChatPageMessage.FailedChange({ reason }),
          }),
        );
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
      return ({ card, chat, revision, index, text }) =>
        changed(taverne.editMessage(card, chat, index, { payload: { revision, text } }));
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
      return ({ card, chat, revision, index, hidden }) =>
        changed(taverne.hideMessage(card, chat, index, { payload: { revision, hidden } }));
    }),
  );
}

export class DeleteMessage extends Command.Service<DeleteMessage>()("chat/DeleteMessage", {
  args: Change,
  success: ChatPageMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, revision, index }) =>
        changed(taverne.deleteMessage(card, chat, index, { params: { revision } }));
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
      return ({ card, chat, revision, index, swipe }) =>
        changed(taverne.pickSwipe(card, chat, index, { payload: { revision, swipe } }));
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
      return ({ card, chat, revision, name }) =>
        withReason(taverne.renameChat(card, chat, { payload: { name, revision } })).pipe(
          Effect.match({
            onSuccess: (renamed) => ChatPageMessage.OpenedChat({ chat: renamed.name }),
            onFailure: (reason) => ChatPageMessage.FailedChange({ reason }),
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
      return ({ card, chat, revision }) =>
        withReason(taverne.deleteChat(card, chat, { params: { revision } })).pipe(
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
  args: { index: Schema.Number, token: Schema.Number },
  success: ChatPageMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.succeed(({ index, token }) =>
      Effect.sleep(undoWindow).pipe(
        Effect.as(ChatPageMessage.CompletedWaitForUndo({ index, token })),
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

export class CopyText extends Command.Service<CopyText>()("chat/CopyText", {
  args: { text: Schema.String },
}) {
  static readonly layer = this.toLayer(
    Effect.succeed(({ text }) =>
      Effect.tryPromise(() => navigator.clipboard.writeText(text)).pipe(Effect.ignore),
    ),
  );
}
