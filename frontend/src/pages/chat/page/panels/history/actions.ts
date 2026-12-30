import { Command, Query, UiSchema } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Chats_Found } from "../../../../../api/generated.ts";
import { Taverne, withReason } from "../../../../../api/Taverne.ts";
import { byOwner, Owner } from "../../../../../queries/chats/Owner.ts";
import { ChatsTag } from "../../../../../queries/tags.ts";

export const SortSchema = Schema.Literals(["recent", "messages", "name"]);

export const ChatsPanelMessage = UiSchema.TaggedEnum({
  UpdatedQuery: { text: Schema.String },
  PickedSort: { sort: SortSchema },
  ClickedChat: { chat: Schema.String },
  ClickedHit: { chat: Schema.String, message: Schema.Number },
  ClickedQuickNew: {},
  ToggledNewOptions: {},
  UpdatedNewName: { text: Schema.String },
  PickedGreeting: { index: Schema.Number },
  SubmittedCustomNew: {},
  CancelledNewOptions: {},
  ClickedRename: { chat: Schema.String },
  UpdatedRename: { text: Schema.String },
  SubmittedRename: {},
  CancelledRename: {},
  ClickedDelete: { chat: Schema.String },
  ConfirmedDelete: {},
  CancelledDelete: {},
  ClickedClose: {},
  PressedEscape: {},
  SucceededStartChat: { chat: Schema.String },
  SucceededRenameChat: { oldName: Schema.String, newName: Schema.String },
  SucceededDeleteChat: { chat: Schema.String },
  FailedAction: { reason: Schema.String },
});
export type ChatsPanelMessage = typeof ChatsPanelMessage.Type;

export const ChatsPanelEvents = UiSchema.TaggedEnum({
  RequestedClose: {},
  Picked: { chat: Schema.String, at: Schema.NullOr(Schema.Number) },
  Created: { chat: Schema.String },
  RenamedActive: { chat: Schema.String },
  DeletedActive: {},
});
export type ChatsPanelEvents = typeof ChatsPanelEvents.Type;

export class SearchOwnerChats extends Query.Service<SearchOwnerChats>()(
  "queries/SearchOwnerChats",
  {
    args: { owner: Owner, q: Schema.String },
    success: Schema.Array(Chats_Found),
    error: Schema.String,
    staleTime: "30 seconds",
    tags: [ChatsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, q }) =>
        withReason(
          taverne.searchChats({
            params: {
              q,
              limit: 25,
              ...byOwner<{ readonly card?: string; readonly group?: string }>(owner, {
                card: (card) => ({ card }),
                group: (group) => ({ group }),
              }),
            },
          }),
        );
    }),
  );
}

export class StartChat extends Command.Service<StartChat>()("chat/StartChat", {
  args: {
    owner: Owner,
    name: Schema.NullOr(Schema.String),
    greeting: Schema.Number,
  },
  success: ChatsPanelMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, name, greeting }) =>
        withReason(
          byOwner<Effect.Effect<{ readonly name: string }, unknown>>(owner, {
            card: (card) =>
              taverne.createChat(card, {
                payload: {
                  greeting,
                  ...(name === null ? {} : { name }),
                },
              }),
            group: (group) => taverne.startGroupChat(group, undefined),
          }),
        ).pipe(
          Effect.match({
            onSuccess: (created) => ChatsPanelMessage.SucceededStartChat({ chat: created.name }),
            onFailure: (reason) => ChatsPanelMessage.FailedAction({ reason }),
          }),
        );
    }),
  );
}

export class RenameListedChat extends Command.Service<RenameListedChat>()("chat/RenameListedChat", {
  args: {
    owner: Owner,
    chat: Schema.String,
    name: Schema.String,
    revision: Schema.NullOr(Schema.String),
  },
  success: ChatsPanelMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, name, revision }) =>
        withReason(
          byOwner<Effect.Effect<{ readonly name: string }, unknown>>(owner, {
            card: (card) =>
              (revision !== null
                ? Effect.succeed(revision)
                : taverne
                    .readChat(card, chat, { params: { limit: 1 } })
                    .pipe(Effect.map((page) => page.revision))
              ).pipe(
                Effect.flatMap((rev) =>
                  taverne.renameChat(card, chat, { payload: { name, revision: rev } }),
                ),
              ),
            group: (group) => taverne.renameGroupChat(group, chat, { payload: { name } }),
          }),
        ).pipe(
          Effect.match({
            onSuccess: (renamed) =>
              ChatsPanelMessage.SucceededRenameChat({ oldName: chat, newName: renamed.name }),
            onFailure: (reason) => ChatsPanelMessage.FailedAction({ reason }),
          }),
        );
    }),
  );
}

export class DeleteListedChat extends Command.Service<DeleteListedChat>()("chat/DeleteListedChat", {
  args: {
    owner: Owner,
    chat: Schema.String,
    revision: Schema.NullOr(Schema.String),
  },
  success: ChatsPanelMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, revision }) =>
        withReason(
          byOwner<Effect.Effect<unknown, unknown>>(owner, {
            card: (card) =>
              (revision !== null
                ? Effect.succeed(revision)
                : taverne
                    .readChat(card, chat, { params: { limit: 1 } })
                    .pipe(Effect.map((page) => page.revision))
              ).pipe(
                Effect.flatMap((rev) =>
                  taverne.deleteChat(card, chat, { params: { revision: rev } }),
                ),
              ),
            group: (group) => taverne.deleteGroupChat(group, chat, undefined),
          }),
        ).pipe(
          Effect.match({
            onSuccess: () => ChatsPanelMessage.SucceededDeleteChat({ chat }),
            onFailure: (reason) => ChatsPanelMessage.FailedAction({ reason }),
          }),
        );
    }),
  );
}
