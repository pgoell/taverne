import { Command, UiSchema } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { SettingsTag } from "../../../queries/tags.ts";
import { Draft, DraftField } from "./PromptEditor.ts";

export const Entry = Schema.Struct({ identifier: Schema.String, enabled: Schema.Boolean });
export type Entry = typeof Entry.Type;

export const FilterKind = Schema.Literals(["all", "enabled", "disabled"]);
export type FilterKind = typeof FilterKind.Type;

export const PromptsMessage = UiSchema.TaggedEnum({
  PickedPreset: { name: Schema.String },
  ToggledPrompt: { identifier: Schema.String, enabled: Schema.Boolean },
  ClickedMove: { identifier: Schema.String, by: Schema.Literals([-1, 1]) },
  StartedDrag: { identifier: Schema.String },
  DroppedOn: { target: Schema.String },
  EndedDrag: {},
  ClickedAdd: {},
  ClickedEdit: { identifier: Schema.String },
  ClickedDelete: { identifier: Schema.String },
  UpdatedField: { field: DraftField, value: Schema.String },
  ToggledForbid: { forbid: Schema.Boolean },
  UpdatedFilter: { filter: FilterKind },
  UpdatedSearch: { text: Schema.String },
  ClickedCancel: {},
  SubmittedPrompt: {},
  SucceededSaveOrder: {},
  FailedSaveOrder: { reason: Schema.String },
  SucceededPickPreset: { name: Schema.String },
  SucceededChangePrompt: { name: Schema.String },
  SucceededDeletePrompt: {},
  FailedChangePrompt: { reason: Schema.String },
});
export type PromptsMessage = typeof PromptsMessage.Type;

export const whole = (text: string) => {
  const parsed = Number.parseInt(text, 10);
  return Number.isNaN(parsed) ? 0 : parsed;
};

export class PickPreset extends Command.Service<PickPreset>()("settings/PromptsPickPreset", {
  args: { name: Schema.String },
  success: PromptsMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ name }) =>
        withReason(taverne.pickActivePreset({ payload: { name } })).pipe(
          Effect.match({
            onSuccess: () => PromptsMessage.SucceededPickPreset({ name }),
            onFailure: (reason) => PromptsMessage.FailedChangePrompt({ reason }),
          }),
        );
    }),
  );
}

export class SaveOrder extends Command.Service<SaveOrder>()("settings/SaveOrder", {
  args: { preset: Schema.String, order: Schema.Array(Entry) },
  success: PromptsMessage,
  mode: "queue",
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ preset, order }) =>
        withReason(taverne.setPromptOrder(preset, { payload: { order } })).pipe(
          Effect.match({
            onSuccess: () => PromptsMessage.SucceededSaveOrder(),
            onFailure: (reason) => PromptsMessage.FailedSaveOrder({ reason }),
          }),
        );
    }),
  );
}

export class ChangePrompt extends Command.Service<ChangePrompt>()("settings/ChangePrompt", {
  args: { preset: Schema.String, draft: Draft },
  success: PromptsMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ preset, draft: { identifier, injection_depth, injection_order, ...changed } }) => {
        const payload = {
          ...changed,
          injection_depth: whole(injection_depth),
          injection_order: whole(injection_order),
        };
        const saved =
          identifier === ""
            ? withReason(taverne.createPresetPrompt(preset, { payload }))
            : withReason(taverne.changePresetPrompt(preset, identifier, { payload }));
        return saved.pipe(
          Effect.match({
            onSuccess: () => PromptsMessage.SucceededChangePrompt({ name: changed.name }),
            onFailure: (reason) => PromptsMessage.FailedChangePrompt({ reason }),
          }),
        );
      };
    }),
  );
}

export class DeletePrompt extends Command.Service<DeletePrompt>()("settings/DeletePrompt", {
  args: { preset: Schema.String, identifier: Schema.String },
  success: PromptsMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ preset, identifier }) =>
        withReason(taverne.deletePresetPrompt(preset, identifier, undefined)).pipe(
          Effect.match({
            onSuccess: () => PromptsMessage.SucceededDeletePrompt(),
            onFailure: (reason) => PromptsMessage.FailedChangePrompt({ reason }),
          }),
        );
    }),
  );
}
