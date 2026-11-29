import { Command, UiSchema } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { WorldsTag } from "../../queries/tags.ts";

export const WorldsMessage = UiSchema.TaggedEnum({
  UpdatedNewName: { text: Schema.String },
  SubmittedNewWorld: {},
  ToggledGlobal: { name: Schema.String, global: Schema.Boolean },
  ClickedEntry: { uid: Schema.String },
  UpdatedEntry: { uid: Schema.String, key: Schema.String, value: Schema.Json },
  ClickedAddEntry: {},
  ClickedDeleteEntry: { uid: Schema.String },
  ClickedSave: {},
  ClickedDiscard: {},
  SucceededSave: {},
  PickedGlobal: {},
  OpenedWorld: { name: Schema.String },
  FailedChange: { reason: Schema.String },
});
export type WorldsMessage = typeof WorldsMessage.Type;

const failed = (reason: string) => WorldsMessage.FailedChange({ reason });

const World = Schema.Record(Schema.String, Schema.Json);

export class SaveWorld extends Command.Service<SaveWorld>()("worlds/SaveWorld", {
  args: { name: Schema.String, world: World, created: Schema.Boolean },
  success: WorldsMessage,
  invalidates: () => [WorldsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ name, world, created }) =>
        withReason(taverne.saveWorld(name, { payload: world })).pipe(
          Effect.match({
            onSuccess: () =>
              created ? WorldsMessage.OpenedWorld({ name }) : WorldsMessage.SucceededSave(),
            onFailure: failed,
          }),
        );
    }),
  );
}

export class PickGlobalWorlds extends Command.Service<PickGlobalWorlds>()(
  "worlds/PickGlobalWorlds",
  {
    args: { names: Schema.Array(Schema.String) },
    success: WorldsMessage,
    invalidates: () => [WorldsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ names }) =>
        withReason(taverne.pickGlobalWorlds({ payload: { names } })).pipe(
          Effect.match({ onSuccess: () => WorldsMessage.PickedGlobal(), onFailure: failed }),
        );
    }),
  );
}
