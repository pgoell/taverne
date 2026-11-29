import { Command, UiSchema } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Taverne, uploadOf, withReason } from "../../../../api/Taverne.ts";
import { BackgroundsTag, ChatsTag } from "../../../../queries/tags.ts";

export const BackgroundPickerMessage = UiSchema.TaggedEnum({
  PickedBackground: { name: Schema.String },
  ClickedClear: {},
  ChoseFiles: { files: Schema.Array(Schema.instanceOf(File)) },
  ClickedRemove: { name: Schema.String },
  ClickedKeep: {},
  ClickedRemoveNow: { name: Schema.String },
  ClickedClose: {},
  PressedEscape: {},
  ChangedBackground: {},
  FailedChange: { reason: Schema.String },
});
export type BackgroundPickerMessage = typeof BackgroundPickerMessage.Type;

/** What the picker reports: that the person is done with it. */
export const BackgroundPickerEvents = UiSchema.TaggedEnum({ RequestedClose: {} });
export type BackgroundPickerEvents = typeof BackgroundPickerEvents.Type;

const Lock = { card: Schema.String, chat: Schema.String, name: Schema.NullOr(Schema.String) };

const changed = <A, E, R>(call: Effect.Effect<A, E, R>) =>
  withReason(call).pipe(
    Effect.match({
      onSuccess: () => BackgroundPickerMessage.ChangedBackground(),
      onFailure: (reason) => BackgroundPickerMessage.FailedChange({ reason }),
    }),
  );

export class LockBackground extends Command.Service<LockBackground>()(
  "backgrounds/LockBackground",
  { args: Lock, success: BackgroundPickerMessage, invalidates: () => [ChatsTag] },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, name }) =>
        changed(taverne.lockChatBackground(card, chat, { payload: { name } }));
    }),
  );
}

/**
 * Stores a picture as a background and locks it to the chat at once, so that
 * choosing a file from the picker is the whole of the gesture. The name the
 * server stored it under is the one the chat locks, which is not the file's
 * own when it held characters no file name may hold.
 */
export class UploadBackground extends Command.Service<UploadBackground>()(
  "backgrounds/UploadBackground",
  {
    args: { card: Schema.String, chat: Schema.String, file: Schema.instanceOf(File) },
    success: BackgroundPickerMessage,
    invalidates: () => [BackgroundsTag, ChatsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, file }) =>
        changed(
          uploadOf(file).pipe(
            Effect.flatMap((upload) => taverne.upload.uploadBackground(file.name, upload)),
            Effect.map((answer) => (Array.isArray(answer) ? answer[0] : answer).name),
            Effect.flatMap((name) => taverne.lockChatBackground(card, chat, { payload: { name } })),
          ),
        );
    }),
  );
}

export class DeleteBackground extends Command.Service<DeleteBackground>()(
  "backgrounds/DeleteBackground",
  {
    args: { name: Schema.String },
    success: BackgroundPickerMessage,
    invalidates: () => [BackgroundsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ name }) => changed(taverne.deleteBackground(name, undefined));
    }),
  );
}
