import { Command, UiSchema } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Quick_replies_Shown, Quick_replies_Switched } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { fieldsOf, freshSet, QuickReplySet } from "../../../queries/extensions/quickReplies/Set.ts";
import { QuickRepliesTag, SettingsTag } from "../../../queries/tags.ts";
import { ReplyFlag, ReplyText, SetFlag } from "./sets.ts";

const Place = Schema.Literals([-1, 1]);

export const QuickRepliesMessage = UiSchema.TaggedEnum({
  ToggledEnabled: { on: Schema.Boolean },
  ToggledCombined: { on: Schema.Boolean },
  AddedSet: { set: Schema.String },
  RemovedSet: { at: Schema.Number },
  MovedSet: { at: Schema.Number, by: Place },
  ShownSet: { at: Schema.Number, visible: Schema.Boolean },
  PickedSet: { name: Schema.String },
  LoadedSet: {},
  ClosedSet: {},
  ClickedNewSet: {},
  UpdatedNewSet: { text: Schema.String },
  SubmittedNewSet: {},
  ClickedRenameSet: {},
  UpdatedRenameSet: { text: Schema.String },
  SubmittedRenameSet: {},
  CancelledRenameSet: {},
  ClickedDeleteSet: {},
  ToggledSetFlag: { field: SetFlag, on: Schema.Boolean },
  UpdatedColor: { text: Schema.String },
  ClickedAddReply: {},
  RemovedReply: { at: Schema.Number },
  MovedReply: { at: Schema.Number, by: Place },
  UpdatedReplyText: { at: Schema.Number, field: ReplyText, text: Schema.String },
  ToggledReplyFlag: { at: Schema.Number, field: ReplyFlag, on: Schema.Boolean },
  ToggledReplyOpen: { at: Schema.Number },
  AddedContextLink: { at: Schema.Number, set: Schema.String },
  RemovedContextLink: { at: Schema.Number, which: Schema.Number },
  ToggledContextChained: { at: Schema.Number, which: Schema.Number, chained: Schema.Boolean },
  SubmittedSet: {},
  SucceededChange: {},
  FailedChange: { reason: Schema.String },
});
export type QuickRepliesMessage = typeof QuickRepliesMessage.Type;

const changed = <A, E, R>(call: Effect.Effect<A, E, R>) =>
  withReason(call).pipe(
    Effect.match({
      onSuccess: () => QuickRepliesMessage.SucceededChange(),
      onFailure: (reason) => QuickRepliesMessage.FailedChange({ reason }),
    }),
  );

export class SetSwitches extends Command.Service<SetSwitches>()("settings/SetQuickReplySwitches", {
  args: { switches: Quick_replies_Switched },
  success: QuickRepliesMessage,
  invalidates: () => [QuickRepliesTag, SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ switches }) => changed(taverne.setQuickReplySwitches({ payload: { ...switches } }));
    }),
  );
}

export class PickGlobalSets extends Command.Service<PickGlobalSets>()(
  "settings/PickQuickReplySets",
  {
    args: { sets: Schema.Array(Quick_replies_Shown) },
    success: QuickRepliesMessage,
    invalidates: () => [QuickRepliesTag, SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ sets }) => changed(taverne.pickQuickReplySets({ payload: { sets } }));
    }),
  );
}

export class SaveSet extends Command.Service<SaveSet>()("settings/SaveQuickReplySet", {
  args: { set: QuickReplySet },
  success: QuickRepliesMessage,
  invalidates: () => [QuickRepliesTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ set }) => changed(taverne.saveQuickReplySet(set.name, { payload: fieldsOf(set) }));
    }),
  );
}

export class CreateSet extends Command.Service<CreateSet>()("settings/CreateQuickReplySet", {
  args: { name: Schema.String },
  success: QuickRepliesMessage,
  invalidates: () => [QuickRepliesTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ name }) =>
        changed(taverne.saveQuickReplySet(name, { payload: fieldsOf(freshSet(name)) }));
    }),
  );
}

export class DeleteSet extends Command.Service<DeleteSet>()("settings/DeleteQuickReplySet", {
  args: { name: Schema.String },
  success: QuickRepliesMessage,
  invalidates: () => [QuickRepliesTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ name }) => changed(taverne.deleteQuickReplySet(name, undefined));
    }),
  );
}

export class RenameSet extends Command.Service<RenameSet>()("settings/RenameQuickReplySet", {
  args: { name: Schema.String, to: Schema.String },
  success: QuickRepliesMessage,
  invalidates: () => [QuickRepliesTag, SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ name, to }) =>
        changed(taverne.renameQuickReplySet(name, { payload: { name: to } }));
    }),
  );
}
