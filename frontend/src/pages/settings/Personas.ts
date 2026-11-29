import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { ImageUp, Plus, Star } from "lucide";
import type { Personas_Shown } from "../../api/generated.ts";
import { Taverne, uploadOf, withReason } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { input, Note, Panel, quietButton, saveButton } from "../../components/ui/Panel.ts";
import { ListPersonas } from "../../queries/settings/ListPersonas.ts";
import { SettingsTag } from "../../queries/tags.ts";

const PersonasMessage = UiSchema.TaggedEnum({
  ClickedNew: {},
  ClickedEdit: { avatar: Schema.String, name: Schema.String, description: Schema.String },
  UpdatedName: { text: Schema.String },
  UpdatedDescription: { text: Schema.String },
  SubmittedPersona: {},
  CancelledEdit: {},
  ClickedDefault: { avatar: Schema.String },
  ClickedDelete: { avatar: Schema.String },
  ChosePicture: { avatar: Schema.String, files: Schema.Array(Schema.instanceOf(File)) },
  SucceededPicture: {},
  SucceededChange: {},
  FailedChange: { reason: Schema.String },
});
type PersonasMessage = typeof PersonasMessage.Type;

const changed = <A, E, R>(call: Effect.Effect<A, E, R>) =>
  withReason(call).pipe(
    Effect.match({
      onSuccess: () => PersonasMessage.SucceededChange(),
      onFailure: (reason) => PersonasMessage.FailedChange({ reason }),
    }),
  );

class WritePersona extends Command.Service<WritePersona>()("settings/WritePersona", {
  args: {
    avatar: Schema.String,
    kept: Schema.Record(Schema.String, Schema.Json),
    name: Schema.String,
    description: Schema.String,
  },
  success: PersonasMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ avatar, kept, name, description }) =>
        changed(taverne.writePersona(avatar, { payload: { ...kept, name, description } }));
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

const Editing = Schema.Struct({
  avatar: Schema.NullOr(Schema.String),
  name: Schema.String,
  description: Schema.String,
});

const PersonasModel = Schema.Struct({
  editing: Schema.NullOr(Editing),
  error: Schema.String,
  picture: Schema.Number,
});
type PersonasModel = typeof PersonasModel.Type;

const PersonasDef = Html.component({
  name: "Personas",
  model: PersonasModel,
  message: PersonasMessage,
  queries: { personas: { query: ListPersonas, args: () => ({}) } },
});

type H = Html.H<PersonasMessage>;

/** The picture file a new persona is kept under, as SillyTavern names it. */
const avatarFor = (name: string) =>
  `${Date.now()}-${name.replace(/[^\p{L}\p{N}]+/gu, "-").replace(/^-|-$/g, "") || "persona"}.png`;

const thumbnailOf = (avatar: string, version: number) =>
  `/api/personas/${encodeURIComponent(avatar)}/thumbnail?v=${version}`;

const Portrait = (h: H, persona: Personas_Shown, version: number) =>
  h.label
    .class(
      cn(
        "group/picture relative flex size-14 shrink-0 cursor-pointer items-center justify-center overflow-hidden rounded-full bg-primary/20 text-lg font-semibold ring-2 ring-border transition hover:ring-primary/60",
      ),
    )
    .attr("title", "Change picture")
    .children(
      (persona.name ?? "?").charAt(0).toUpperCase(),
      h.div
        .class(cn("absolute inset-0 bg-cover bg-center bg-(image:--picture)"))
        .style({ "--picture": `url("${thumbnailOf(persona.avatar, version)}")` }),
      h.span
        .class(
          cn(
            "absolute inset-0 flex items-center justify-center bg-black/55 opacity-0 transition-opacity group-hover/picture:opacity-100",
          ),
        )
        .children(Icon(h, ImageUp, "size-5")),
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
    );

const PersonaCard = (h: H, persona: Personas_Shown, isDefault: boolean, version: number) =>
  h.article.class(cn("flex gap-4 rounded-lg border border-border bg-black/15 p-4")).children(
    Portrait(h, persona, version),
    h.div.class(cn("flex min-w-0 flex-1 flex-col gap-1")).children(
      h.div
        .class(cn("flex items-center gap-2"))
        .children(
          h.h3.class(cn("truncate font-semibold")).children(persona.name ?? persona.avatar),
          isDefault &&
            h.span
              .class(
                cn(
                  "inline-flex items-center gap-1 rounded-full bg-primary/15 px-2 py-0.5 text-[11px] text-primary",
                ),
              )
              .children(Icon(h, Star, "size-3 fill-current"), "default"),
        ),
      h.p
        .class(cn("line-clamp-2 text-sm text-muted-foreground"))
        .children(persona.description || "No description yet."),
      h.div.class(cn("mt-1 flex gap-1")).children(
        h.button
          .class(cn(quietButton, "h-7 px-2 text-xs"))
          .attr("type", "button")
          .on(
            "click",
            PersonasMessage.ClickedEdit({
              avatar: persona.avatar,
              name: persona.name ?? "",
              description: persona.description ?? "",
            }),
          )
          .children("Edit"),
        !isDefault &&
          h.button
            .class(cn(quietButton, "h-7 px-2 text-xs"))
            .attr("type", "button")
            .on("click", PersonasMessage.ClickedDefault({ avatar: persona.avatar }))
            .children("Make default"),
      ),
    ),
  );

const Editor = (h: H, editing: typeof Editing.Type) =>
  h.form
    .class(cn("flex flex-col gap-3 rounded-lg border border-primary/30 bg-black/20 p-4"))
    .on("submit", PersonasMessage.SubmittedPersona())
    .children(
      h.input
        .class(input)
        .attrs({ "aria-label": "Name", placeholder: "Name" })
        .value(editing.name)
        .on("input", ({ value }) => PersonasMessage.UpdatedName({ text: value })),
      h.textarea
        .class(cn(input, "h-auto min-h-28 py-2 leading-6"))
        .attrs({
          "aria-label": "Description",
          placeholder: "Who you are in the story: {{user}} in prompts reads this.",
          rows: "5",
        })
        .value(editing.description)
        .on("input", ({ value }) => PersonasMessage.UpdatedDescription({ text: value })),
      h.div.class(cn("flex items-center gap-2")).children(
        editing.avatar !== null &&
          h.button
            .class(cn(quietButton, "hover:text-destructive"))
            .attr("type", "button")
            .on("click", PersonasMessage.ClickedDelete({ avatar: editing.avatar }))
            .children("Delete"),
        h.span.class(cn("flex-1")),
        h.button
          .class(quietButton)
          .attr("type", "button")
          .on("click", PersonasMessage.CancelledEdit())
          .children("Cancel"),
        h.button
          .class(saveButton)
          .attr("type", "submit")
          .disabled(editing.name.trim() === "")
          .children("Save persona"),
      ),
    );

const view = PersonasDef.fragment((h, model: PersonasModel) => {
  const listed = AsyncResult.getOrElse(h.queries.personas, () => undefined);
  const personas = listed?.personas ?? [];
  return Panel(h, "Personas", "Who you write as. A new chat starts with the default one.").children(
    Note(h, model.error, "error"),
    model.editing !== null && model.editing.avatar === null && Editor(h, model.editing),
    personas.length === 0 &&
      model.editing === null &&
      h.p.class(cn("text-sm text-muted-foreground")).children("No personas yet."),
    h.div
      .class(cn("grid gap-3 lg:grid-cols-2"))
      .children(
        ...personas.map((persona) =>
          model.editing !== null && model.editing.avatar === persona.avatar
            ? Editor(h, model.editing)
            : PersonaCard(h, persona, listed?.default === persona.avatar, model.picture),
        ),
      ),
    model.editing === null &&
      h.button
        .class(cn(quietButton, "self-start"))
        .attr("type", "button")
        .on("click", PersonasMessage.ClickedNew())
        .children(Icon(h, Plus, "size-4"), "New persona"),
  );
});

/** The settings tab for the personas the user writes as. */
export const PersonasNoDeps = PersonasDef.make({
  init: () => ({ editing: null, error: "", picture: Date.now() }),
  update: {
    ClickedNew: ($) =>
      $.evolve({ editing: { avatar: null, name: "", description: "" }, error: "" }),
    ClickedEdit: ($, editing) => $.evolve({ editing, error: "" }),
    UpdatedName: ($, { text }) =>
      $.evolve({ editing: (editing) => (editing === null ? null : { ...editing, name: text }) }),
    UpdatedDescription: ($, { text }) =>
      $.evolve({
        editing: (editing) => (editing === null ? null : { ...editing, description: text }),
      }),
    SubmittedPersona: ($) => {
      const editing = $.model.editing;
      if (editing === null || editing.name.trim() === "") return $.model;
      const name = editing.name.trim();
      const listed = AsyncResult.getOrElse($.queries.personas, () => undefined)?.personas ?? [];
      const { avatar: _avatar, ...kept } = listed.find(
        (persona) => persona.avatar === editing.avatar,
      ) ?? { avatar: "" };
      return $.evolve({ editing: null, error: "" }).run(
        WritePersona.make({
          avatar: editing.avatar ?? avatarFor(name),
          kept,
          name,
          description: editing.description,
        }),
      );
    },
    CancelledEdit: ($) => $.evolve({ editing: null }),
    ClickedDefault: ($, { avatar }) => $.run(PickDefaultPersona.make({ avatar })),
    ClickedDelete: ($, { avatar }) =>
      $.evolve({ editing: null }).run(DeletePersona.make({ avatar })),
    ChosePicture: ($, { avatar, files }) => {
      const file = files[0];
      return file === undefined
        ? $.model
        : $.evolve({ error: "" }).run(ReplacePersonaPicture.make({ avatar, file }));
    },
    SucceededPicture: ($) => $.evolve({ picture: Date.now() }),
    SucceededChange: ($) => $.evolve({ error: "" }),
    FailedChange: ($, { reason }) => $.evolve({ error: reason }),
  },
  view,
});

export const Personas = PersonasNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ListPersonas.layer,
      WritePersona.layer,
      PickDefaultPersona.layer,
      DeletePersona.layer,
      ReplacePersonaPicture.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
