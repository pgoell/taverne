import { Command, Component, Query, UiSchema } from "@effect/ui";
import { Html, HtmlSubscription } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { History, RotateCcw, X } from "lucide";
import { Chats_Backup } from "../../../../api/generated.ts";
import { Taverne, uploadOf, withReason } from "../../../../api/Taverne.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { glass } from "../../../../components/ui/glass.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import { ChatsTag } from "../../../../queries/tags.ts";
import { ChatPageMessage } from "../../actions.ts";

const chatMediaType = (name: string) =>
  name.toLowerCase().endsWith(".json") ? "application/json" : "application/jsonl";

/** Imports a SillyTavern/Chub/RisuAI chat file onto the current character. */
export class ImportChatFile extends Command.Service<ImportChatFile>()("chat/ImportChatFile", {
  args: { card: Schema.String, file: Schema.instanceOf(File) },
  success: ChatPageMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, file }) =>
        uploadOf(file).pipe(
          Effect.flatMap((upload) =>
            withReason(
              taverne.upload.importChat(card, {
                bytes: upload.bytes,
                type: chatMediaType(file.name),
              }),
            ),
          ),
          Effect.match({
            onSuccess: (answer) => {
              const imported = Array.isArray(answer) ? answer[0] : answer;
              return imported.names[0] === undefined
                ? ChatPageMessage.FailedChange({ reason: "No chats were found in that file." })
                : ChatPageMessage.OpenedChat({ chat: imported.names[0] });
            },
            onFailure: (reason) => ChatPageMessage.FailedChange({ reason }),
          }),
        );
    }),
  );
}

class ListBackups extends Query.Service<ListBackups>()("queries/ListBackups", {
  args: { card: Schema.String },
  success: Schema.Array(Chats_Backup),
  error: Schema.String,
  staleTime: "30 seconds",
  tags: [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card }) => withReason(taverne.listBackups(card, undefined));
    }),
  );
}

const BackupPickerMessage = UiSchema.TaggedEnum({
  ClickedRestore: { backup: Schema.String },
  SucceededRestore: { chat: Schema.String },
  FailedRestore: { reason: Schema.String },
  ClickedClose: {},
  PressedEscape: {},
});
type BackupPickerMessage = typeof BackupPickerMessage.Type;

const BackupPickerEvents = UiSchema.TaggedEnum({
  RequestedClose: {},
  RestoredChat: { chat: Schema.String },
});

class RestoreBackup extends Command.Service<RestoreBackup>()("chat/RestoreBackup", {
  args: { card: Schema.String, backup: Schema.String },
  success: BackupPickerMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, backup }) =>
        withReason(taverne.restoreBackup(card, backup, { payload: {} })).pipe(
          Effect.match({
            onSuccess: ({ name }) => BackupPickerMessage.SucceededRestore({ chat: name }),
            onFailure: (reason) => BackupPickerMessage.FailedRestore({ reason }),
          }),
        );
    }),
  );
}

const BackupPickerModel = Schema.Struct({
  restoring: Schema.NullOr(Schema.String),
  error: Schema.String,
});
type BackupPickerModel = typeof BackupPickerModel.Type;

const BackupPickerDef = Html.component({
  name: "BackupPicker",
  props: Schema.Struct({ card: Schema.String }),
  model: BackupPickerModel,
  message: BackupPickerMessage,
  events: BackupPickerEvents,
  queries: { backups: { query: ListBackups, args: ({ props }) => ({ card: props.card }) } },
});

type H = Html.H<BackupPickerMessage>;

const formatStamp = (stamp: string | null | undefined, fallback: string) => {
  if (typeof stamp !== "string" || stamp.length !== 15) return fallback;
  return `${stamp.slice(0, 4)}-${stamp.slice(4, 6)}-${stamp.slice(6, 8)} ${stamp.slice(9, 11)}:${stamp.slice(11, 13)}:${stamp.slice(13, 15)}`;
};

const formatBytes = (size: number) =>
  size < 1024
    ? `${size} B`
    : size < 1024 * 1024
      ? `${(size / 1024).toFixed(1)} KB`
      : `${(size / (1024 * 1024)).toFixed(1)} MB`;

const Row = (h: H, backup: Chats_Backup, restoring: string | null) => {
  const busy = restoring !== null;
  const active = restoring === backup.name;
  return h.div
    .class(
      cn("flex items-center gap-3 rounded-lg border border-border bg-black/15 px-3 py-2.5 text-sm"),
    )
    .children(
      Icon(h, History, "size-4 shrink-0 text-muted-foreground"),
      h.div
        .class(cn("min-w-0 flex-1"))
        .children(
          h.div.class(cn("truncate font-medium")).children(formatStamp(backup.stamp, backup.name)),
          h.div
            .class(cn("truncate text-xs text-muted-foreground"))
            .children(`${formatBytes(backup.size)} - ${backup.name}`),
        ),
      h.button
        .class(
          cn(
            "inline-flex h-9 shrink-0 items-center gap-1.5 rounded-md bg-primary px-3 text-xs font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:opacity-40 sm:h-8",
          ),
        )
        .attr("type", "button")
        .disabled(busy)
        .on("click", BackupPickerMessage.ClickedRestore({ backup: backup.name }))
        .children(Icon(h, RotateCcw, "size-3.5"), active ? "Restoring…" : "Restore"),
    );
};

const view = BackupPickerDef.fragment((h, model: BackupPickerModel) => {
  const backups = AsyncResult.getOrElse(h.queries.backups, () => []);
  const failed = AsyncResult.isFailure(h.queries.backups);
  const loading = AsyncResult.isInitial(h.queries.backups);
  return h.div
    .class(cn("fixed inset-0 z-30 flex items-end justify-center sm:items-center"))
    .children(
      h.div
        .class(cn("absolute inset-0 bg-background/70 backdrop-blur-sm"))
        .on("click", BackupPickerMessage.ClickedClose()),
      h.div
        .class(
          cn(
            glass,
            "relative flex max-h-[85dvh] w-full flex-col gap-3 rounded-t-2xl rounded-b-none bg-glass-strong p-4 max-sm:border-x-0 max-sm:border-b-0 max-sm:pb-[max(1rem,env(safe-area-inset-bottom))] sm:m-4 sm:max-w-xl sm:rounded-xl",
          ),
        )
        .attrs({ role: "dialog", "aria-modal": "true", "aria-label": "Restore chat backup" })
        .children(
          h.div
            .class(cn("flex items-start gap-3 sm:items-center"))
            .children(
              h.div
                .class(cn("min-w-0 flex-1 sm:flex sm:items-baseline sm:gap-3"))
                .children(
                  h.h2.class(cn("font-serif text-lg")).children("Restore backup"),
                  h.p
                    .class(cn("text-xs text-muted-foreground"))
                    .children("Restores as a new chat; existing chats stay untouched."),
                ),
              h.button
                .class(
                  cn(
                    "ml-auto flex size-10 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-9",
                  ),
                )
                .attrs({ type: "button", "aria-label": "Close" })
                .on("click", BackupPickerMessage.ClickedClose())
                .children(Icon(h, X)),
            ),
          model.error !== "" &&
            h.p
              .class(cn("rounded-md bg-destructive/15 px-3 py-2 text-sm text-destructive"))
              .attr("role", "alert")
              .children(model.error),
          failed
            ? h.p
                .class(cn("py-6 text-center text-sm text-destructive"))
                .attr("role", "alert")
                .children("Backups could not be loaded.")
            : loading
              ? h.p
                  .class(cn("py-6 text-center text-sm text-muted-foreground"))
                  .children("Loading backups…")
              : backups.length === 0
                ? h.p
                    .class(cn("py-6 text-center text-sm text-muted-foreground"))
                    .children("No backups have been saved for this character yet.")
                : h.div
                    .class(cn("flex flex-1 flex-col gap-2 overflow-y-auto"))
                    .children(...backups.map((backup) => Row(h, backup, model.restoring))),
        ),
    );
});

/** Dialog listing a character's timestamped chat backups with non-destructive restore. */
export const BackupPickerNoDeps = BackupPickerDef.make({
  init: () => ({ restoring: null, error: "" }),
  update: {
    ClickedRestore: ($, { backup }) =>
      $.model.restoring !== null
        ? $.model
        : $.evolve({ restoring: backup, error: "" }).run(
            RestoreBackup.make({ card: $.props.card, backup }),
          ),
    SucceededRestore: ($, { chat }) =>
      $.evolve({ restoring: null, error: "" }).emit(BackupPickerEvents.RestoredChat({ chat })),
    FailedRestore: ($, { reason }) => $.evolve({ restoring: null, error: reason }),
    ClickedClose: ($) => $.emit(BackupPickerEvents.RequestedClose()),
    PressedEscape: ($) => $.emit(BackupPickerEvents.RequestedClose()),
  },
  subscriptions: () => [
    HtmlSubscription.onDocument(
      "keydown",
      ({ key, defaultPrevented }) =>
        key === "Escape" && !defaultPrevented ? BackupPickerMessage.PressedEscape() : undefined,
      { preventDefault: true },
    ),
  ],
  view,
});

export const BackupPicker = BackupPickerNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ListBackups.layer, RestoreBackup.layer).pipe(Layer.provide(Taverne.layer())),
  ),
);
