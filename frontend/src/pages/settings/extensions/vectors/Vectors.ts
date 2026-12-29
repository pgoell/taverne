import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { FileUp, Trash2 } from "lucide";
import type { Data_bank_Listed, Vectors_Settings } from "../../../../api/generated.ts";
import { Taverne, uploadOf, withReason } from "../../../../api/Taverne.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import {
  input,
  Note,
  Panel,
  quietButton,
  Switch,
  saveButton,
} from "../../../../components/ui/Panel.ts";
import { Unsaved } from "../../../../components/unsaved/Unsaved.ts";
import { SettingsTag } from "../../../../queries/tags.ts";
import { ListGlobalDataBank, ReadVectorSettings } from "./queries.ts";

const SettingValue = Schema.Union([Schema.String, Schema.Number, Schema.Boolean]);
const Changed = Schema.Record(Schema.String, SettingValue);
type Changed = typeof Changed.Type;

const VectorsMessage = UiSchema.TaggedEnum({
  UpdatedField: { key: Schema.String, value: SettingValue },
  ClickedSave: {},
  ClickedDiscard: {},
  ChoseFile: { files: Schema.Array(Schema.instanceOf(File)) },
  ToggledFile: { url: Schema.String, disabled: Schema.Boolean },
  ClickedRemoveFile: { url: Schema.String },
  SucceededSave: { what: Schema.String },
  SucceededBank: { what: Schema.String },
  FailedSave: { reason: Schema.String },
});
type VectorsMessage = typeof VectorsMessage.Type;

class SaveVectorSettings extends Command.Service<SaveVectorSettings>()(
  "settings/SaveVectorSettings",
  { args: { changed: Changed }, success: VectorsMessage, invalidates: () => [SettingsTag] },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ changed }) =>
        withReason(taverne.changeVectorSettings({ payload: changed })).pipe(
          Effect.match({
            onSuccess: () => VectorsMessage.SucceededSave({ what: "Saved." }),
            onFailure: (reason) => VectorsMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

class UploadDataBankFile extends Command.Service<UploadDataBankFile>()(
  "settings/UploadDataBankFile",
  {
    args: { file: Schema.instanceOf(File) },
    success: VectorsMessage,
    invalidates: () => [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ file }) =>
        uploadOf(file).pipe(
          Effect.flatMap((upload) => withReason(taverne.upload.addFile(file.name, upload))),
          Effect.flatMap((answer) => {
            const stored = Array.isArray(answer) ? answer[0] : answer;
            return withReason(
              taverne.addGlobalDataBank({
                payload: {
                  url: stored.url,
                  name: stored.name,
                  size: stored.size,
                  created: stored.created,
                },
              }),
            );
          }),
          Effect.match({
            onSuccess: () => VectorsMessage.SucceededBank({ what: "Added to Data Bank." }),
            onFailure: (reason) => VectorsMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

class ToggleDataBankFile extends Command.Service<ToggleDataBankFile>()(
  "settings/ToggleDataBankFile",
  {
    args: { url: Schema.String, disabled: Schema.Boolean },
    success: VectorsMessage,
    invalidates: () => [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ url, disabled }) =>
        withReason(taverne.switchDataBank({ payload: { url, disabled } })).pipe(
          Effect.match({
            onSuccess: () => VectorsMessage.SucceededBank({ what: "" }),
            onFailure: (reason) => VectorsMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

class RemoveDataBankFile extends Command.Service<RemoveDataBankFile>()(
  "settings/RemoveDataBankFile",
  { args: { url: Schema.String }, success: VectorsMessage, invalidates: () => [SettingsTag] },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ url }) =>
        withReason(taverne.removeGlobalDataBank({ params: { url } })).pipe(
          Effect.match({
            onSuccess: () => VectorsMessage.SucceededBank({ what: "Removed from Data Bank." }),
            onFailure: (reason) => VectorsMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

const VectorsModel = Schema.Struct({
  draft: Changed,
  uploading: Schema.Boolean,
  status: Schema.String,
  error: Schema.String,
});
type VectorsModel = typeof VectorsModel.Type;

const VectorsDef = Html.component({
  name: "Vectors",
  model: VectorsModel,
  message: VectorsMessage,
  queries: {
    settings: { query: ReadVectorSettings, args: () => ({}) },
    files: { query: ListGlobalDataBank, args: () => ({}) },
  },
});

type H = Html.H<VectorsMessage>;

const orUndefined = <A, E>(result: AsyncResult.AsyncResult<A, E>): A | undefined =>
  AsyncResult.getOrElse(result, () => undefined);

const strOf = (
  settings: Vectors_Settings | undefined,
  draft: Changed,
  key: keyof Vectors_Settings,
  fallback = "",
) => {
  const drafted = draft[key];
  if (typeof drafted === "string") return drafted;
  const held = settings?.[key];
  return typeof held === "string" ? held : fallback;
};

const numOf = (
  settings: Vectors_Settings | undefined,
  draft: Changed,
  key: keyof Vectors_Settings,
  fallback: number,
) => {
  const drafted = draft[key];
  if (typeof drafted === "number") return drafted;
  const held = settings?.[key];
  return typeof held === "number" ? held : fallback;
};

const boolOf = (
  settings: Vectors_Settings | undefined,
  draft: Changed,
  key: keyof Vectors_Settings,
) => {
  const drafted = draft[key];
  if (typeof drafted === "boolean") return drafted;
  return settings?.[key] === true;
};

const sources: ReadonlyArray<readonly [string, string]> = [
  ["openrouter", "OpenRouter"],
  ["openai", "OpenAI"],
  ["vllm", "vLLM"],
  ["transformers", "Transformers (SillyTavern local — inactive in taverne)"],
];

const positions: ReadonlyArray<readonly [number, string]> = [
  [0, "Below main prompt"],
  [2, "Above main prompt"],
  [1, "In chat at depth"],
];

const formatSize = (bytes: number | undefined) => {
  if (bytes === undefined || bytes < 1024) return `${bytes ?? 0} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
};

const NumberField = (
  h: H,
  label: string,
  hint: string,
  key: keyof Vectors_Settings,
  value: number,
  options: { readonly min: number; readonly max: number; readonly step: number },
) =>
  h.label.class(cn("flex flex-col gap-1.5")).children(
    h.span.class(cn("text-sm font-medium")).children(label),
    h.input
      .class(cn(input, "tabular-nums"))
      .attrs({
        type: "number",
        min: String(options.min),
        max: String(options.max),
        step: String(options.step),
      })
      .value(String(value))
      .on("input", ({ value: raw }) => {
        const parsed = Number(raw);
        return Number.isFinite(parsed)
          ? VectorsMessage.UpdatedField({ key, value: parsed })
          : undefined;
      }),
    h.span.class(cn("text-xs text-muted-foreground")).children(hint),
  );

const ToggleRow = (
  h: H,
  key: keyof Vectors_Settings,
  label: string,
  hint: string,
  checked: boolean,
) =>
  h.div
    .class(cn("flex items-center gap-3"))
    .children(
      Switch(h, checked, label, VectorsMessage.UpdatedField({ key, value: !checked })),
      h.div
        .class(cn("min-w-0 flex-1"))
        .children(
          h.div.class(cn("text-sm font-medium")).children(label),
          h.p.class(cn("text-xs text-muted-foreground")).children(hint),
        ),
    );

const FileRow = (h: H, file: Data_bank_Listed) =>
  h.div
    .class(
      cn(
        "flex items-center gap-3 rounded-lg px-2 py-2 text-sm hover:bg-accent/50",
        file.disabled && "opacity-60",
      ),
    )
    .children(
      Switch(
        h,
        !file.disabled,
        `Use ${file.name}`,
        VectorsMessage.ToggledFile({ url: file.url, disabled: !file.disabled }),
      ),
      h.div
        .class(cn("min-w-0 flex-1"))
        .children(
          h.div.class(cn("truncate font-medium")).children(file.name),
          h.div
            .class(cn("text-xs text-muted-foreground"))
            .children(`${formatSize(file.size)} · ${file.url}`),
        ),
      h.button
        .class(
          cn(
            "flex size-8 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-destructive/15 hover:text-destructive",
          ),
        )
        .attrs({ type: "button", "aria-label": `Remove ${file.name}`, title: "Remove" })
        .on("click", VectorsMessage.ClickedRemoveFile({ url: file.url }))
        .children(Icon(h, Trash2, "size-4")),
    );

const EmbeddingPanel = (
  h: H,
  settings: Vectors_Settings | undefined,
  draft: Changed,
  source: string,
) => {
  const modelKey =
    source === "openai" ? "openai_model" : source === "vllm" ? "vllm_model" : "openrouter_model";
  return Panel(
    h,
    "Embeddings",
    "Which provider embeds messages, lorebook entries and Data Bank files into _taverne/vectors.sqlite.",
  ).children(
    h.div.class(cn("grid gap-4 sm:grid-cols-2")).children(
      h.label.class(cn("flex flex-col gap-1.5")).children(
        h.span.class(cn("text-sm font-medium")).children("Source"),
        h.select
          .class(input)
          .value(source)
          .on("change", ({ value }) => VectorsMessage.UpdatedField({ key: "source", value }))
          .children(...sources.map(([id, label]) => h.option.attr("value", id).children(label))),
      ),
      source !== "transformers" &&
        h.label.class(cn("flex flex-col gap-1.5")).children(
          h.span.class(cn("text-sm font-medium")).children("Embedding model"),
          h.input
            .class(input)
            .attrs({ placeholder: "openai/text-embedding-3-small" })
            .value(strOf(settings, draft, modelKey))
            .on("input", ({ value }) => VectorsMessage.UpdatedField({ key: modelKey, value })),
        ),
    ),
    (source === "vllm" || source === "openai") &&
      h.label.class(cn("flex flex-col gap-1.5")).children(
        h.span.class(cn("text-sm font-medium")).children("Custom endpoint URL"),
        h.input
          .class(input)
          .attrs({ type: "url", placeholder: "http://127.0.0.1:8000/v1" })
          .value(strOf(settings, draft, "alt_endpoint_url"))
          .on("input", ({ value }) =>
            VectorsMessage.UpdatedField({ key: "alt_endpoint_url", value }),
          ),
      ),
    h.div.class(cn("grid gap-4 sm:grid-cols-2")).children(
      NumberField(
        h,
        "Query messages",
        "Newest messages used to query memory.",
        "query",
        numOf(settings, draft, "query", 2),
        {
          min: 1,
          max: 20,
          step: 1,
        },
      ),
      NumberField(
        h,
        "Score threshold",
        "Minimum cosine similarity from 0 to 1.",
        "score_threshold",
        numOf(settings, draft, "score_threshold", 0.25),
        { min: 0, max: 1, step: 0.05 },
      ),
    ),
  );
};

const RecallPanels = (h: H, settings: Vectors_Settings | undefined, draft: Changed) => [
  Panel(
    h,
    "Chat memory",
    "Bring older messages back into context by semantic similarity.",
  ).children(
    ToggleRow(
      h,
      "enabled_chats",
      "Enable chat memory",
      "Embeds chat history and injects the closest older messages each turn.",
      boolOf(settings, draft, "enabled_chats"),
    ),
    h.div.class(cn("grid gap-4 sm:grid-cols-3")).children(
      NumberField(
        h,
        "Insert count",
        "Max recalled messages.",
        "insert",
        numOf(settings, draft, "insert", 5),
        {
          min: 1,
          max: 50,
          step: 1,
        },
      ),
      NumberField(
        h,
        "Protect recent",
        "Newest messages never recalled.",
        "protect",
        numOf(settings, draft, "protect", 5),
        {
          min: 0,
          max: 100,
          step: 1,
        },
      ),
      NumberField(
        h,
        "Depth",
        "Injection depth in chat.",
        "depth",
        numOf(settings, draft, "depth", 2),
        {
          min: 0,
          max: 100,
          step: 1,
        },
      ),
    ),
    h.label.class(cn("flex flex-col gap-1.5")).children(
      h.span.class(cn("text-sm font-medium")).children("Placement"),
      h.select
        .class(input)
        .value(String(numOf(settings, draft, "position", 1)))
        .on("change", ({ value }) =>
          VectorsMessage.UpdatedField({ key: "position", value: Number(value) }),
        )
        .children(
          ...positions.map(([id, label]) => h.option.attr("value", String(id)).children(label)),
        ),
    ),
  ),
  Panel(
    h,
    "World Info vectors",
    "Activate lorebook entries by meaning in addition to keywords.",
  ).children(
    ToggleRow(
      h,
      "enabled_world_info",
      "Enable lorebook semantic matching",
      "Matches lorebook entries marked vectorized against recent messages.",
      boolOf(settings, draft, "enabled_world_info"),
    ),
    ToggleRow(
      h,
      "enabled_for_all",
      "Match every lorebook entry",
      "Score all enabled entries, not only entries marked vectorized.",
      boolOf(settings, draft, "enabled_for_all"),
    ),
    NumberField(
      h,
      "Max entries",
      "Maximum lorebook entries activated by similarity per turn.",
      "max_entries",
      numOf(settings, draft, "max_entries", 5),
      { min: 1, max: 50, step: 1 },
    ),
  ),
];

const DataBankPanel = (
  h: H,
  settings: Vectors_Settings | undefined,
  draft: Changed,
  files: ReadonlyArray<Data_bank_Listed>,
  uploading: boolean,
) =>
  Panel(
    h,
    "Data Bank",
    "Reference documents chunked and recalled across every chat when relevant.",
  ).children(
    ToggleRow(
      h,
      "enabled_files",
      "Enable Data Bank recall",
      "Injects the closest chunks from enabled Data Bank files.",
      boolOf(settings, draft, "enabled_files"),
    ),
    h.div.class(cn("grid gap-4 sm:grid-cols-3")).children(
      NumberField(
        h,
        "Chunks per turn",
        "Max chunks injected.",
        "chunk_count_db",
        numOf(settings, draft, "chunk_count_db", 5),
        {
          min: 1,
          max: 30,
          step: 1,
        },
      ),
      NumberField(
        h,
        "Chunk size",
        "Characters per chunk.",
        "chunk_size_db",
        numOf(settings, draft, "chunk_size_db", 2048),
        {
          min: 128,
          max: 16384,
          step: 128,
        },
      ),
      NumberField(
        h,
        "Overlap %",
        "Overlap between chunks.",
        "overlap_percent_db",
        numOf(settings, draft, "overlap_percent_db", 10),
        {
          min: 0,
          max: 50,
          step: 5,
        },
      ),
    ),
    h.div.class(cn("flex items-center justify-between gap-2 border-t border-border pt-3")).children(
      h.span
        .class(cn("text-xs font-medium tracking-wide text-muted-foreground uppercase"))
        .children(`Global files (${files.length})`),
      h.label
        .class(
          cn(
            "inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-md bg-primary px-3 text-xs font-semibold text-primary-foreground transition-colors hover:bg-primary/90",
            uploading && "pointer-events-none opacity-50",
          ),
        )
        .children(
          Icon(h, FileUp, "size-3.5"),
          uploading ? "Uploading…" : "Add file",
          h.input
            .class(cn("sr-only"))
            .attrs({ type: "file", accept: ".txt,.md,.json,.jsonl,.csv,.xml,.html" })
            .value("")
            .on("change", ({ files: picked }) => VectorsMessage.ChoseFile({ files: picked })),
        ),
    ),
    files.length > 0
      ? h.div.class(cn("-mx-2 flex flex-col")).children(...files.map((file) => FileRow(h, file)))
      : Note(h, "No global Data Bank files yet. Upload a text or markdown document to index it."),
  );

const view = VectorsDef.fragment((h, model: VectorsModel) => {
  const settings = orUndefined(h.queries.settings);
  const files = AsyncResult.getOrElse(h.queries.files, () => []);
  const source = strOf(settings, model.draft, "source", "openrouter");
  const dirty = Object.keys(model.draft).length > 0;
  return h.div
    .class(cn("flex flex-col gap-4"))
    .children(
      EmbeddingPanel(h, settings, model.draft, source),
      ...RecallPanels(h, settings, model.draft),
      DataBankPanel(h, settings, model.draft, files, model.uploading),
      h.div
        .class(cn("flex items-center justify-end gap-2"))
        .children(
          Note(h, model.error, "error"),
          Note(h, model.status),
          h.button
            .class(quietButton)
            .attr("type", "button")
            .disabled(!dirty)
            .on("click", VectorsMessage.ClickedDiscard())
            .children("Discard"),
          h.button
            .class(saveButton)
            .attr("type", "button")
            .disabled(!dirty)
            .on("click", VectorsMessage.ClickedSave())
            .children("Save settings"),
        ),
      Unsaved(h, { props: { dirty } }),
    );
});

/** The settings tab for vector storage, semantic memory, and Data Bank files. */
export const VectorsNoDeps = VectorsDef.make({
  init: () => ({ draft: {}, uploading: false, status: "", error: "" }),
  update: {
    UpdatedField: ($, { key, value }) =>
      $.evolve({ draft: (draft) => ({ ...draft, [key]: value }), status: "", error: "" }),
    ClickedSave: ($) =>
      Object.keys($.model.draft).length === 0
        ? $.model
        : $.evolve({ status: "", error: "" }).run(
            SaveVectorSettings.make({ changed: $.model.draft }),
          ),
    ClickedDiscard: ($) => $.evolve({ draft: {}, status: "", error: "" }),
    ChoseFile: ($, { files }) => {
      const file = files[0];
      return file === undefined
        ? $.model
        : $.evolve({ uploading: true, status: "", error: "" }).run(
            UploadDataBankFile.make({ file }),
          );
    },
    ToggledFile: ($, { url, disabled }) =>
      $.evolve({ error: "" }).run(ToggleDataBankFile.make({ url, disabled })),
    ClickedRemoveFile: ($, { url }) =>
      $.evolve({ error: "" }).run(RemoveDataBankFile.make({ url })),
    SucceededSave: ($, { what }) =>
      $.evolve({ draft: {}, uploading: false, status: what, error: "" }),
    SucceededBank: ($, { what }) => $.evolve({ uploading: false, status: what, error: "" }),
    FailedSave: ($, { reason }) => $.evolve({ uploading: false, error: reason }),
  },
  view,
});

export const Vectors = VectorsNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ReadVectorSettings.layer,
      ListGlobalDataBank.layer,
      SaveVectorSettings.layer,
      UploadDataBankFile.layer,
      ToggleDataBankFile.layer,
      RemoveDataBankFile.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
