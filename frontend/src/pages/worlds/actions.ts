import { Command, UiSchema } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { SettingsTag, WorldsTag } from "../../queries/tags.ts";
import { storedName, validWorldName, type World } from "./editor/entries.ts";

export const WorldsMessage = UiSchema.TaggedEnum({
  UpdatedNewName: { text: Schema.String },
  SubmittedNewWorld: {},
  ToggledGlobal: { name: Schema.String, global: Schema.Boolean },
  UpdatedFilter: { text: Schema.String },
  ClickedStartRename: {},
  UpdatedRenameText: { text: Schema.String },
  SubmittedRename: {},
  CancelledRename: {},
  ClickedDeleteWorld: {},
  DeletedWorld: {},
  ChoseImport: { files: Schema.Array(Schema.instanceOf(File)) },
  ClickedEntry: { uid: Schema.String },
  UpdatedEntry: { uid: Schema.String, key: Schema.String, value: Schema.Json },
  UpdatedKeys: { uid: Schema.String, key: Schema.String, text: Schema.String },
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

const WorldSchema = Schema.Record(Schema.String, Schema.Json);

export class SaveWorld extends Command.Service<SaveWorld>()("worlds/SaveWorld", {
  args: { name: Schema.String, world: WorldSchema, created: Schema.Boolean },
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
    invalidates: () => [WorldsTag, SettingsTag],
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

export class RenameWorld extends Command.Service<RenameWorld>()("worlds/RenameWorld", {
  args: { from: Schema.String, to: Schema.String },
  success: WorldsMessage,
  invalidates: () => [WorldsTag, SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ from, to }) =>
        withReason(taverne.renameWorld(from, { payload: { name: to } })).pipe(
          Effect.match({
            onSuccess: ({ name }) => WorldsMessage.OpenedWorld({ name }),
            onFailure: failed,
          }),
        );
    }),
  );
}

export class DeleteWorld extends Command.Service<DeleteWorld>()("worlds/DeleteWorld", {
  args: { name: Schema.String },
  success: WorldsMessage,
  invalidates: () => [WorldsTag, SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ name }) =>
        withReason(taverne.deleteWorld(name, undefined)).pipe(
          Effect.match({ onSuccess: () => WorldsMessage.DeletedWorld(), onFailure: failed }),
        );
    }),
  );
}

const parseImportedWorld = (raw: string): World | string => {
  try {
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
      return "Imported file must be a JSON object.";
    }
    const record = parsed as Record<string, Schema.Json>;
    const entries = record.entries;
    if (typeof entries === "object" && entries !== null && !Array.isArray(entries)) {
      return record;
    }
    return 'Imported file must contain an "entries" object.';
  } catch {
    return "Imported file is not valid JSON.";
  }
};

export class ImportWorld extends Command.Service<ImportWorld>()("worlds/ImportWorld", {
  args: { file: Schema.instanceOf(File) },
  success: WorldsMessage,
  invalidates: () => [WorldsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ file }) =>
        Effect.tryPromise({
          try: () => file.text(),
          catch: () => "Could not read the selected file.",
        }).pipe(
          Effect.flatMap((text) => {
            const parsed = parseImportedWorld(text);
            if (typeof parsed === "string") return Effect.fail(parsed);
            const rawName = file.name.replace(/\.json$/i, "").trim();
            const name = validWorldName(rawName) ? storedName(rawName) : "Imported Lorebook";
            return withReason(taverne.saveWorld(name, { payload: parsed })).pipe(Effect.as(name));
          }),
          Effect.match({
            onSuccess: (name) => WorldsMessage.OpenedWorld({ name }),
            onFailure: failed,
          }),
        );
    }),
  );
}
