import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { BookOpen, ImageUp, Plus, Search, Star, WandSparkles } from "lucide";
import type { Personas_Shown } from "../../../api/generated.ts";
import {
  personaPictureUrl,
  personaThumbnailUrl,
  Taverne,
  uploadOf,
  withReason,
} from "../../../api/Taverne.ts";
import { Lightbox, LightboxState, lightboxKey } from "../../../components/lightbox/Lightbox.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { input, Note, Panel, quietButton, saveButton } from "../../../components/ui/Panel.ts";
import { ListPersonas } from "../../../queries/settings/ListPersonas.ts";
import { SettingsTag } from "../../../queries/tags.ts";
import { ListWorlds } from "../../../queries/worlds/ListWorlds.ts";
import { assistantUrl } from "../../../routes.ts";
import { blankEditing, Editing, PersonaEditor } from "./PersonaEditor.ts";

const PersonasMessage = UiSchema.TaggedEnum({
  UpdatedSearch: { text: Schema.String },
  ClickedNew: {},
  ClickedEdit: {
    avatar: Schema.String,
    name: Schema.String,
    title: Schema.String,
    description: Schema.String,
    position: Schema.Number,
    depth: Schema.Number,
    role: Schema.Number,
    lorebook: Schema.String,
  },
  UpdatedField: {
    field: Schema.Literals(["name", "title", "description", "lorebook"]),
    value: Schema.String,
  },
  UpdatedNumber: {
    field: Schema.Literals(["position", "depth", "role"]),
    value: Schema.Number,
  },
  ChoseNewPicture: { files: Schema.Array(Schema.instanceOf(File)) },
  SubmittedPersona: {},
  CancelledEdit: {},
  ClickedDefault: { avatar: Schema.String },
  ClickedDelete: { avatar: Schema.String },
  ChosePicture: { avatar: Schema.String, files: Schema.Array(Schema.instanceOf(File)) },
  ClickedInspectImage: { state: LightboxState },
  ClosedLightbox: {},
  SucceededPicture: {},
  SucceededChange: { uploaded: Schema.Boolean },
  FailedChange: { reason: Schema.String },
});
type PersonasMessage = typeof PersonasMessage.Type;

const changed = <A, E, R>(call: Effect.Effect<A, E, R>, uploaded = false) =>
  withReason(call).pipe(
    Effect.match({
      onSuccess: () => PersonasMessage.SucceededChange({ uploaded }),
      onFailure: (reason) => PersonasMessage.FailedChange({ reason }),
    }),
  );

class WritePersona extends Command.Service<WritePersona>()("settings/WritePersona", {
  args: {
    avatar: Schema.String,
    kept: Schema.Record(Schema.String, Schema.Json),
    name: Schema.String,
    title: Schema.String,
    description: Schema.String,
    position: Schema.Number,
    depth: Schema.Number,
    role: Schema.Number,
    lorebook: Schema.String,
    file: Schema.NullOr(Schema.instanceOf(File)),
  },
  success: PersonasMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ avatar, kept, name, title, description, position, depth, role, lorebook, file }) =>
        taverne
          .writePersona(avatar, {
            payload: { ...kept, name, title, description, position, depth, role, lorebook },
          })
          .pipe(
            Effect.flatMap(() =>
              file === null
                ? Effect.void
                : uploadOf(file).pipe(
                    Effect.flatMap((upload) =>
                      taverne.upload.replacePersonaPicture(avatar, upload),
                    ),
                  ),
            ),
            (call) => changed(call, file !== null),
          );
    }),
  );
}

class PickDefaultPersona extends Command.Service<PickDefaultPersona>()(
  "settings/PickDefaultPersona",
  { args: { avatar: Schema.String }, success: PersonasMessage, invalidates: () => [SettingsTag] },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ avatar }) => changed(taverne.pickDefaultPersona({ payload: { avatar } }));
    }),
  );
}

class DeletePersona extends Command.Service<DeletePersona>()("settings/DeletePersona", {
  args: { avatar: Schema.String },
  success: PersonasMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ avatar }) => changed(taverne.deletePersona(avatar, undefined));
    }),
  );
}

class ReplacePersonaPicture extends Command.Service<ReplacePersonaPicture>()(
  "settings/ReplacePersonaPicture",
  {
    args: { avatar: Schema.String, file: Schema.instanceOf(File) },
    success: PersonasMessage,
    invalidates: () => [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ avatar, file }) =>
        uploadOf(file).pipe(
          Effect.flatMap((upload) =>
            withReason(taverne.upload.replacePersonaPicture(avatar, upload)),
          ),
          Effect.match({
            onSuccess: () => PersonasMessage.SucceededPicture(),
            onFailure: (reason) => PersonasMessage.FailedChange({ reason }),
          }),
        );
    }),
  );
}

const PersonasModel = Schema.Struct({
  search: Schema.String,
  editing: Schema.NullOr(Editing),
  confirmDelete: Schema.Boolean,
  error: Schema.String,
  picture: Schema.Number,
  viewing: Schema.NullOr(LightboxState),
});
type PersonasModel = typeof PersonasModel.Type;

const PersonasDef = Html.component({
  name: "Personas",
  model: PersonasModel,
  message: PersonasMessage,
  queries: {
    personas: { query: ListPersonas, args: () => ({}) },
    worlds: { query: ListWorlds, args: () => ({}) },
  },
});

type H = Html.H<PersonasMessage>;

/** The picture file a new persona is kept under, as SillyTavern names it. */
const avatarFor = (name: string) =>
  `${Date.now()}-${name.replace(/[^\p{L}\p{N}]+/gu, "-").replace(/^-|-$/g, "") || "persona"}.png`;

const versionOf = (version: number) => (version === 0 ? undefined : version);

const PortraitButton = (
  h: H,
  persona: Personas_Shown,
  version: number,
  onInspect: PersonasMessage,
) =>
  h.button
    .class(
      cn(
        "relative flex size-14 shrink-0 cursor-zoom-in items-center justify-center overflow-hidden rounded-full bg-primary/20 text-lg font-semibold ring-2 ring-border transition hover:ring-primary/60",
      ),
    )
    .attrs({
      type: "button",
      title: `View picture of ${persona.name ?? persona.avatar}`,
      "aria-label": `View picture of ${persona.name ?? persona.avatar}`,
    })
    .on("click", onInspect)
    .children(
      (persona.name ?? "?").charAt(0).toUpperCase(),
      h.div.class(cn("absolute inset-0 bg-cover bg-top bg-(image:--picture)")).style({
        "--picture": `url("${personaThumbnailUrl(persona.avatar, versionOf(version))}")`,
      }),
    );

const PersonaCard = (
  h: H,
  persona: Personas_Shown,
  isDefault: boolean,
  isEditing: boolean,
  version: number,
  onInspect: PersonasMessage,
) =>
  h.article
    .class(
      cn(
        "flex gap-3.5 rounded-xl border border-border bg-black/15 p-3.5 transition-colors",
        isEditing && "border-primary/50 bg-primary/8",
      ),
    )
    .children(
      PortraitButton(h, persona, version, onInspect),
      h.div.class(cn("flex min-w-0 flex-1 flex-col gap-1")).children(
        h.div
          .class(cn("flex flex-wrap items-center gap-1.5"))
          .children(
            h.h3.class(cn("truncate font-semibold")).children(persona.name || persona.avatar),
            persona.title !== undefined &&
              persona.title !== "" &&
              h.span
                .class(
                  cn(
                    "max-w-36 truncate rounded-full bg-muted px-2 py-0.5 text-[11px] text-muted-foreground",
                  ),
                )
                .children(persona.title),
            isDefault &&
              h.span
                .class(
                  cn(
                    "inline-flex items-center gap-1 rounded-full bg-primary/15 px-2 py-0.5 text-[11px] text-primary",
                  ),
                )
                .children(Icon(h, Star, "size-3 fill-current"), "Default"),
          ),
        h.p
          .class(cn("line-clamp-2 text-sm text-muted-foreground"))
          .children(persona.description || "No description yet."),
        persona.lorebook !== undefined &&
          persona.lorebook !== "" &&
          h.span
            .class(cn("inline-flex items-center gap-1 text-xs text-muted-foreground/85"))
            .children(Icon(h, BookOpen, "size-3"), persona.lorebook),
        h.div.class(cn("mt-1.5 flex flex-wrap items-center gap-1.5 sm:mt-1 sm:gap-1")).children(
          h.button
            .class(
              cn(
                quietButton,
                "h-9 border border-border bg-black/15 px-2.5 text-xs sm:h-7 sm:border-0 sm:bg-transparent sm:px-2",
              ),
            )
            .attr("type", "button")
            .on(
              "click",
              PersonasMessage.ClickedEdit({
                avatar: persona.avatar,
                name: persona.name ?? "",
                title: persona.title ?? "",
                description: persona.description ?? "",
                position: persona.position ?? 0,
                depth: persona.depth ?? 2,
                role: persona.role ?? 0,
                lorebook: persona.lorebook ?? "",
              }),
            )
            .children("Edit"),
          !isDefault &&
            h.button
              .class(
                cn(
                  quietButton,
                  "h-9 border border-border bg-black/15 px-2.5 text-xs sm:h-7 sm:border-0 sm:bg-transparent sm:px-2",
                ),
              )
              .attr("type", "button")
              .on("click", PersonasMessage.ClickedDefault({ avatar: persona.avatar }))
              .children("Make default"),
          h.label
            .class(
              cn(
                quietButton,
                "h-9 cursor-pointer border border-border bg-black/15 px-2.5 text-xs sm:h-7 sm:border-0 sm:bg-transparent sm:px-2",
              ),
            )
            .attr("title", "Change picture")
            .children(
              Icon(h, ImageUp, "size-3.5"),
              "Picture",
              h.input
                .class(cn("sr-only"))
                .attrs({
                  type: "file",
                  accept: "image/png,image/jpeg,image/webp,image/gif",
                  "aria-label": `Change picture of ${persona.name ?? persona.avatar}`,
                })
                .value("")
                .on("change", ({ files }) =>
                  PersonasMessage.ChosePicture({ avatar: persona.avatar, files }),
                ),
            ),
        ),
      ),
    );

const editorHandlers = {
  onField: (field: "name" | "title" | "description" | "lorebook", value: string) =>
    PersonasMessage.UpdatedField({ field, value }),
  onNumber: (field: "position" | "depth" | "role", value: number) =>
    PersonasMessage.UpdatedNumber({ field, value }),
  onNewPicture: (files: ReadonlyArray<File>) => PersonasMessage.ChoseNewPicture({ files }),
  onReplacePicture: (avatar: string, files: ReadonlyArray<File>) =>
    PersonasMessage.ChosePicture({ avatar, files }),
  onInspect: (state: LightboxState) => PersonasMessage.ClickedInspectImage({ state }),
  onDelete: (avatar: string) => PersonasMessage.ClickedDelete({ avatar }),
  onCancel: PersonasMessage.CancelledEdit(),
  onSubmit: PersonasMessage.SubmittedPersona(),
};

const view = PersonasDef.fragment((h, model: PersonasModel) => {
  const listed = AsyncResult.getOrElse(h.queries.personas, () => undefined);
  const worlds = AsyncResult.getOrElse(h.queries.worlds, () => undefined)?.names ?? [];
  const personas = listed?.personas ?? [];
  const needle = model.search.trim().toLowerCase();
  const shown =
    needle === ""
      ? personas
      : personas.filter((persona) =>
          `${persona.name ?? ""} ${persona.title ?? ""} ${persona.description ?? ""}`
            .toLowerCase()
            .includes(needle),
        );
  const gallery = shown.map((persona) => ({
    src: personaPictureUrl(persona.avatar, versionOf(model.picture)),
    preview: personaThumbnailUrl(persona.avatar, versionOf(model.picture)),
    title: persona.name || persona.avatar,
    ...(persona.title === undefined || persona.title === "" ? {} : { subtitle: persona.title }),
  }));
  return h.div.class(cn("flex flex-col gap-4")).children(
    Panel(
      h,
      "Your personas",
      "Who you write as. A new chat starts with your default persona, and you can switch per chat from the composer.",
    ).children(
      h.div.class(cn("flex flex-wrap items-center gap-2")).children(
        personas.length > 3 &&
          h.div.class(cn("relative min-w-44 flex-1")).children(
            Icon(
              h,
              Search,
              "pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground",
            ),
            h.input
              .class(cn(input, "pl-8"))
              .attrs({
                type: "search",
                placeholder: "Search personas…",
                "aria-label": "Search personas",
              })
              .value(model.search)
              .on("input", ({ value }) => PersonasMessage.UpdatedSearch({ text: value })),
          ),
        h.a
          .class(cn(quietButton, personas.length <= 3 && "ml-auto"))
          .attr("href", assistantUrl())
          .children(Icon(h, WandSparkles, "size-3.5 text-primary"), "Assistant"),
        h.button
          .class(cn(saveButton))
          .attr("type", "button")
          .on("click", PersonasMessage.ClickedNew())
          .children(Icon(h, Plus, "size-4"), "New persona"),
      ),
      Note(h, model.error, "error"),
      model.editing !== null &&
        PersonaEditor(h, {
          editing: model.editing,
          worlds,
          confirmDelete: model.confirmDelete,
          version: versionOf(model.picture),
          handlers: editorHandlers,
        }),
      personas.length === 0 &&
        model.editing === null &&
        h.p.class(cn("text-sm text-muted-foreground")).children("No personas yet."),
      personas.length > 0 &&
        shown.length === 0 &&
        h.p.class(cn("text-sm text-muted-foreground")).children("No personas match your search."),
      shown.length > 0 &&
        h.div
          .class(cn("grid gap-3 lg:grid-cols-2"))
          .children(
            ...shown.map((persona, index) =>
              PersonaCard(
                h,
                persona,
                listed?.default === persona.avatar,
                model.editing?.avatar === persona.avatar,
                model.picture,
                PersonasMessage.ClickedInspectImage({ state: { items: gallery, index } }),
              ),
            ),
          ),
    ),
    model.viewing !== null &&
      Lightbox(h, {
        key: lightboxKey(model.viewing),
        props: { items: model.viewing.items, index: model.viewing.index },
        onEmit: {
          Closed: () => PersonasMessage.ClosedLightbox(),
          RequestedIndex: ({ index }) =>
            PersonasMessage.ClickedInspectImage({
              state: { items: model.viewing?.items ?? [], index },
            }),
        },
      }),
  );
});

/** The settings tab for the personas the user writes as. */
export const PersonasNoDeps = PersonasDef.make({
  init: () => ({
    search: "",
    editing: null,
    confirmDelete: false,
    error: "",
    picture: 0,
    viewing: null,
  }),
  update: {
    UpdatedSearch: ($, { text }) => $.evolve({ search: text }),
    ClickedNew: ($) => $.evolve({ editing: blankEditing, confirmDelete: false, error: "" }),
    ClickedEdit: ($, editing) =>
      $.evolve({ editing: { ...editing, file: null }, confirmDelete: false, error: "" }),
    UpdatedField: ($, { field, value }) =>
      $.evolve({
        editing: (editing) => (editing === null ? null : { ...editing, [field]: value }),
      }),
    UpdatedNumber: ($, { field, value }) =>
      $.evolve({
        editing: (editing) => (editing === null ? null : { ...editing, [field]: value }),
      }),
    ChoseNewPicture: ($, { files }) => {
      const file = files[0] ?? null;
      return $.evolve({
        editing: (editing) => (editing === null ? null : { ...editing, file }),
      });
    },
    SubmittedPersona: ($) => {
      const editing = $.model.editing;
      if (editing === null || editing.name.trim() === "") return $.model;
      const name = editing.name.trim();
      const listed = AsyncResult.getOrElse($.queries.personas, () => undefined)?.personas ?? [];
      const { avatar: _avatar, ...kept } = listed.find(
        (persona) => persona.avatar === editing.avatar,
      ) ?? { avatar: "" };
      return $.evolve({ editing: null, confirmDelete: false, error: "" }).run(
        WritePersona.make({
          avatar: editing.avatar ?? avatarFor(name),
          kept,
          name,
          title: editing.title.trim(),
          description: editing.description,
          position: editing.position,
          depth: editing.depth,
          role: editing.role,
          lorebook: editing.lorebook,
          file: editing.file,
        }),
      );
    },
    CancelledEdit: ($) => $.evolve({ editing: null, confirmDelete: false }),
    ClickedDefault: ($, { avatar }) => $.run(PickDefaultPersona.make({ avatar })),
    ClickedDelete: ($, { avatar }) =>
      $.model.confirmDelete
        ? $.evolve({ editing: null, confirmDelete: false }).run(DeletePersona.make({ avatar }))
        : $.evolve({ confirmDelete: true }),
    ChosePicture: ($, { avatar, files }) => {
      const file = files[0];
      return file === undefined
        ? $.model
        : $.evolve({ error: "" }).run(ReplacePersonaPicture.make({ avatar, file }));
    },
    ClickedInspectImage: ($, { state }) => $.evolve({ viewing: state }),
    ClosedLightbox: ($) => $.evolve({ viewing: null }),
    SucceededPicture: ($) => $.evolve({ picture: Date.now() }),
    SucceededChange: ($, { uploaded }) =>
      uploaded ? $.evolve({ error: "", picture: Date.now() }) : $.evolve({ error: "" }),
    FailedChange: ($, { reason }) => $.evolve({ error: reason }),
  },
  view,
});

export const Personas = PersonasNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ListPersonas.layer,
      ListWorlds.layer,
      WritePersona.layer,
      PickDefaultPersona.layer,
      DeletePersona.layer,
      ReplacePersonaPicture.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
