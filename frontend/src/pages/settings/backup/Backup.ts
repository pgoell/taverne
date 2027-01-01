import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { Download, Upload } from "lucide";
import { ImportReport } from "../../../api/generated.ts";
import { Taverne, uploadOf, withReason, workspaceExportUrl } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { Note, Panel, saveButton } from "../../../components/ui/Panel.ts";
import {
  AssistantTag,
  BackgroundsTag,
  CharactersTag,
  ChatsTag,
  QuickRepliesTag,
  SettingsTag,
  WorldsTag,
} from "../../../queries/tags.ts";

export const BackupMessage = UiSchema.TaggedEnum({
  ChoseArchive: { files: Schema.Array(Schema.instanceOf(File)) },
  SucceededImport: { report: ImportReport },
  FailedImport: { reason: Schema.String },
});
export type BackupMessage = typeof BackupMessage.Type;

export class ImportWorkspace extends Command.Service<ImportWorkspace>()(
  "settings/ImportWorkspace",
  {
    args: { file: Schema.instanceOf(File) },
    success: BackupMessage,
    invalidates: () => [
      ChatsTag,
      CharactersTag,
      WorldsTag,
      SettingsTag,
      BackgroundsTag,
      QuickRepliesTag,
      AssistantTag,
    ],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ file }) =>
        uploadOf(file).pipe(
          Effect.flatMap((upload) => withReason(taverne.upload.importWorkspace(upload))),
          Effect.match({
            onSuccess: (answer) => {
              const report = Array.isArray(answer) ? answer[0] : answer;
              return BackupMessage.SucceededImport({ report });
            },
            onFailure: (reason) => BackupMessage.FailedImport({ reason }),
          }),
        );
    }),
  );
}

const BackupModel = Schema.Struct({
  importing: Schema.Boolean,
  report: Schema.NullOr(ImportReport),
  error: Schema.String,
});
type BackupModel = typeof BackupModel.Type;

const BackupDef = Html.component({
  name: "Backup",
  model: BackupModel,
  message: BackupMessage,
});

/** Formats a byte count for human-readable status notices. */
export const formatBytes = (bytes: number): string => {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
};

/** Summarizes an import response as a concise status line. */
export const importSummary = (report: ImportReport): string => {
  const files = report.imported === 1 ? "1 file" : `${report.imported} files`;
  const skipped = report.skipped === 1 ? "1 skipped" : `${report.skipped} skipped`;
  return `Imported ${files} (${formatBytes(report.bytes)}), ${skipped}.`;
};

const view = BackupDef.fragment((h, model: BackupModel) =>
  h.div.class(cn("flex flex-col gap-4")).children(
    Panel(
      h,
      "Export workspace (.zip)",
      "Download your complete SillyTavern data folder (characters, chats, lorebooks, presets, backgrounds, and settings) as a standard .zip archive. Built for GDPR Art. 20 data portability and zero lock-in — secrets.json and local cache databases are never included.",
    ).children(
      h.div.class(cn("flex flex-wrap items-center gap-3")).children(
        h.a
          .class(cn(saveButton, "w-full justify-center sm:w-auto"))
          .attrs({
            href: workspaceExportUrl(),
            download: "",
          })
          .children(Icon(h, Download, "size-4"), "Export Workspace (.zip)"),
      ),
    ),
    Panel(
      h,
      "Import SillyTavern backup (.zip)",
      "Restore a Taverne export or a SillyTavern default-user .zip archive. Existing secrets.json and API keys are never overwritten, and open tabs reload automatically once the import finishes.",
    ).children(
      h.div.class(cn("flex flex-wrap items-center gap-3")).children(
        h.label
          .class(
            cn(
              saveButton,
              "w-full cursor-pointer justify-center sm:w-auto",
              model.importing && "pointer-events-none opacity-50",
            ),
          )
          .children(
            Icon(h, Upload, "size-4"),
            model.importing ? "Importing…" : "Import SillyTavern Backup (.zip)",
            h.input
              .class(cn("sr-only"))
              .attrs({
                type: "file",
                accept: ".zip,application/zip",
                "aria-label": "Import SillyTavern Backup (.zip)",
              })
              .value("")
              .on("change", ({ files }) => BackupMessage.ChoseArchive({ files })),
          ),
      ),
      model.importing && Note(h, "Importing workspace archive…"),
      !model.importing && model.report !== null && Note(h, importSummary(model.report)),
      Note(h, model.error, "error"),
    ),
  ),
);

/** The settings tab for GDPR Art. 20 workspace export and SillyTavern .zip backup import. */
export const BackupNoDeps = BackupDef.make({
  init: () => ({ importing: false, report: null, error: "" }),
  update: {
    ChoseArchive: ($, { files }) => {
      const file = files[0];
      return file === undefined
        ? $.model
        : $.evolve({ importing: true, report: null, error: "" }).run(
            ImportWorkspace.make({ file }),
          );
    },
    SucceededImport: ($, { report }) => $.evolve({ importing: false, report, error: "" }),
    FailedImport: ($, { reason }) => $.evolve({ importing: false, report: null, error: reason }),
  },
  view,
});

export const Backup = BackupNoDeps.pipe(
  Component.provide(ImportWorkspace.layer.pipe(Layer.provide(Taverne.layer()))),
);
