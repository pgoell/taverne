import { Command, UiSchema } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Groups_Mode, Groups_Strategy } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { fieldsOf, Group, groupOf } from "../../../queries/characters/ListGroups.ts";
import { ChatsTag } from "../../../queries/tags.ts";

export const GroupMessage = UiSchema.TaggedEnum({
  UpdatedName: { text: Schema.String },
  UpdatedFilter: { text: Schema.String },
  ToggledMember: { file: Schema.String },
  MovedMember: { file: Schema.String, by: Schema.Number },
  ToggledMute: { file: Schema.String },
  PickedStrategy: { strategy: Groups_Strategy },
  PickedMode: { mode: Groups_Mode },
  ToggledSelfResponses: {},
  UpdatedDelay: { text: Schema.String },
  ToggledFavourite: {},
  ClickedSave: {},
  ClickedDiscard: {},
  ClickedDelete: {},
  SucceededSave: {},
  CreatedGroup: { group: Schema.String, chat: Schema.NullOr(Schema.String) },
  DeletedGroup: {},
  FailedChange: { reason: Schema.String },
});
export type GroupMessage = typeof GroupMessage.Type;

const failed = (reason: string) => GroupMessage.FailedChange({ reason });

export class CreateGroup extends Command.Service<CreateGroup>()("groups/CreateGroup", {
  args: { group: Group },
  success: GroupMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ group }) =>
        withReason(
          taverne.createGroup({
            payload: {
              name: group.name,
              members: group.members,
              disabled_members: group.muted,
              activation_strategy: group.strategy,
              generation_mode: group.mode,
              allow_self_responses: group.selfResponses,
              auto_mode_delay: group.autoDelay,
              fav: group.fav,
            },
          }),
        ).pipe(
          Effect.flatMap((made) => {
            const id = groupOf(made).id;
            return withReason(taverne.startGroupChat(id, undefined)).pipe(
              Effect.map(({ name }) => GroupMessage.CreatedGroup({ group: id, chat: name })),
              Effect.catch(() =>
                Effect.succeed(GroupMessage.CreatedGroup({ group: id, chat: null })),
              ),
            );
          }),
          Effect.catch((reason) => Effect.succeed(failed(reason))),
        );
    }),
  );
}

export class SaveGroup extends Command.Service<SaveGroup>()("groups/SaveGroup", {
  args: { group: Group },
  success: GroupMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ group }) =>
        withReason(taverne.saveGroup(group.id, { payload: fieldsOf(group) })).pipe(
          Effect.match({ onSuccess: () => GroupMessage.SucceededSave(), onFailure: failed }),
        );
    }),
  );
}

export class DeleteGroup extends Command.Service<DeleteGroup>()("groups/DeleteGroup", {
  args: { group: Schema.String },
  success: GroupMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ group }) =>
        withReason(taverne.deleteGroup(group, undefined)).pipe(
          Effect.match({ onSuccess: () => GroupMessage.DeletedGroup(), onFailure: failed }),
        );
    }),
  );
}
