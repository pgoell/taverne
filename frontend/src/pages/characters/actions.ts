import { Command, UiSchema } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Taverne, uploadOf, withReason } from "../../api/Taverne.ts";
import { CardData } from "../../queries/characters/ReadCard.ts";
import { CharactersTag, SettingsTag, WorldsTag } from "../../queries/tags.ts";

export const CharacterMessage = UiSchema.TaggedEnum({
  UpdatedField: { key: Schema.String, value: Schema.String },
  UpdatedTags: { text: Schema.String },
  PickedWorld: { name: Schema.String },
  AddedExtraWorld: { name: Schema.String },
  RemovedExtraWorld: { name: Schema.String },
  ClickedExtractWorld: {},
  SucceededExtraWorlds: {},
  SucceededExtractWorld: { world: Schema.String },
  UpdatedGreeting: { index: Schema.Number, text: Schema.String },
  ClickedAddGreeting: {},
  ClickedRemoveGreeting: { index: Schema.Number },
  ClickedSave: {},
  ClickedDiscard: {},
  ClickedFavourite: {},
  ChosePicture: { files: Schema.Array(Schema.instanceOf(File)) },
  ClickedPortrait: {},
  ClosedLightbox: {},
  ClickedDelete: {},
  ClickedDuplicate: {},
  SucceededSave: { fields: CardData },
  SucceededPicture: {},
  OpenedCard: { card: Schema.String },
  DeletedCard: {},
  FailedChange: { reason: Schema.String },
});
export type CharacterMessage = typeof CharacterMessage.Type;

const failed = (reason: string) => CharacterMessage.FailedChange({ reason });

export class SaveCard extends Command.Service<SaveCard>()("characters/SaveCard", {
  args: { card: Schema.String, fields: CardData },
  success: CharacterMessage,
  invalidates: () => [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, fields }) =>
        withReason(taverne.changeCharacter(card, { payload: fields })).pipe(
          Effect.match({
            onSuccess: () => CharacterMessage.SucceededSave({ fields }),
            onFailure: failed,
          }),
        );
    }),
  );
}

export class CreateCard extends Command.Service<CreateCard>()("characters/CreateCard", {
  args: { data: CardData },
  success: CharacterMessage,
  invalidates: () => [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ data }) =>
        withReason(
          taverne.createCharacter({
            payload: { spec: "chara_card_v2", spec_version: "2.0", data },
          }),
        ).pipe(
          Effect.match({
            onSuccess: ({ stem }) => CharacterMessage.OpenedCard({ card: stem }),
            onFailure: failed,
          }),
        );
    }),
  );
}

export class ReplacePicture extends Command.Service<ReplacePicture>()("characters/ReplacePicture", {
  args: { card: Schema.String, file: Schema.instanceOf(File) },
  success: CharacterMessage,
  invalidates: () => [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, file }) =>
        uploadOf(file).pipe(
          Effect.flatMap((upload) => withReason(taverne.upload.replacePicture(card, upload))),
          Effect.match({ onSuccess: () => CharacterMessage.SucceededPicture(), onFailure: failed }),
        );
    }),
  );
}

/** Copies the card and writes `edits`, not yet saved on the original, to the copy alone. */
export class DuplicateCard extends Command.Service<DuplicateCard>()("characters/DuplicateCard", {
  args: { card: Schema.String, edits: CardData },
  success: CharacterMessage,
  invalidates: () => [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, edits }) =>
        withReason(
          taverne
            .duplicateCharacter(card, undefined)
            .pipe(
              Effect.tap(({ stem }) =>
                Object.keys(edits).length === 0
                  ? Effect.void
                  : taverne.changeCharacter(stem, { payload: edits }),
              ),
            ),
        ).pipe(
          Effect.match({
            onSuccess: ({ stem }) => CharacterMessage.OpenedCard({ card: stem }),
            onFailure: failed,
          }),
        );
    }),
  );
}

export class SetCharacterWorlds extends Command.Service<SetCharacterWorlds>()(
  "characters/SetCharacterWorlds",
  {
    args: { card: Schema.String, names: Schema.Array(Schema.String) },
    success: CharacterMessage,
    invalidates: () => [CharactersTag, SettingsTag, WorldsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, names }) =>
        withReason(taverne.setCharacterWorlds(card, { payload: { names } })).pipe(
          Effect.match({
            onSuccess: () => CharacterMessage.SucceededExtraWorlds(),
            onFailure: failed,
          }),
        );
    }),
  );
}

export class ExtractCharacterWorld extends Command.Service<ExtractCharacterWorld>()(
  "characters/ExtractCharacterWorld",
  {
    args: { card: Schema.String },
    success: CharacterMessage,
    invalidates: () => [CharactersTag, WorldsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card }) =>
        withReason(taverne.saveCharacterWorld(card, undefined)).pipe(
          Effect.match({
            onSuccess: (shown) => {
              const cardObj = shown.card as {
                readonly data?: { readonly extensions?: { readonly world?: unknown } };
              };
              const world =
                typeof cardObj.data?.extensions?.world === "string"
                  ? cardObj.data.extensions.world
                  : "";
              return CharacterMessage.SucceededExtractWorld({ world });
            },
            onFailure: failed,
          }),
        );
    }),
  );
}

export class DeleteCard extends Command.Service<DeleteCard>()("characters/DeleteCard", {
  args: { card: Schema.String },
  success: CharacterMessage,
  invalidates: () => [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card }) =>
        withReason(taverne.deleteCharacter(card, { params: { chats: false } })).pipe(
          Effect.match({ onSuccess: () => CharacterMessage.DeletedCard(), onFailure: failed }),
        );
    }),
  );
}
