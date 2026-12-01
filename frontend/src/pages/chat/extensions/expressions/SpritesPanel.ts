import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { FileArchive, ImageUp, X } from "lucide";
import { Taverne, uploadOf, withReason } from "../../../../api/Taverne.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import { input, Note, Panel, quietButton } from "../../../../components/ui/Panel.ts";
import { ListSprites, type Sprite, spriteUrl } from "../../../../queries/characters/ListSprites.ts";
import { CharactersTag } from "../../../../queries/tags.ts";

const SpritesMessage = UiSchema.TaggedEnum({
  UpdatedName: { text: Schema.String },
  ChosePicture: { files: Schema.Array(Schema.instanceOf(File)) },
  ChosePack: { files: Schema.Array(Schema.instanceOf(File)) },
  ClickedRemove: { sprite: Schema.String },
  SucceededUpload: {},
  SucceededChange: {},
  FailedChange: { reason: Schema.String },
});
type SpritesMessage = typeof SpritesMessage.Type;

const changed = <A, E, R>(call: Effect.Effect<A, E, R>, sent: () => SpritesMessage) =>
  withReason(call).pipe(
    Effect.match({
      onSuccess: sent,
      onFailure: (reason) => SpritesMessage.FailedChange({ reason }),
    }),
  );

class UploadSprite extends Command.Service<UploadSprite>()("characters/UploadSprite", {
  args: { card: Schema.String, sprite: Schema.String, file: Schema.instanceOf(File) },
  success: SpritesMessage,
  invalidates: () => [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, sprite, file }) =>
        uploadOf(file).pipe(
          Effect.flatMap((upload) =>
            changed(taverne.upload.uploadSprite(card, sprite, upload), () =>
              SpritesMessage.SucceededUpload(),
            ),
          ),
        );
    }),
  );
}

class UploadSpritePack extends Command.Service<UploadSpritePack>()("characters/UploadSpritePack", {
  args: { card: Schema.String, file: Schema.instanceOf(File) },
  success: SpritesMessage,
  invalidates: () => [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, file }) =>
        uploadOf(file).pipe(
          Effect.flatMap((upload) =>
            changed(taverne.upload.uploadSpritePack(card, upload), () =>
              SpritesMessage.SucceededChange(),
            ),
          ),
        );
    }),
  );
}

class DeleteSprite extends Command.Service<DeleteSprite>()("characters/DeleteSprite", {
  args: { card: Schema.String, sprite: Schema.String },
  success: SpritesMessage,
  invalidates: () => [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, sprite }) =>
        changed(taverne.deleteSprite(card, sprite, undefined), () =>
          SpritesMessage.SucceededChange(),
        );
    }),
  );
}

const SpritesModel = Schema.Struct({ name: Schema.String, error: Schema.String });
type SpritesModel = typeof SpritesModel.Type;

const SpritesDef = Html.component({
  name: "Sprites",
  props: Schema.Struct({ card: Schema.String }),
  model: SpritesModel,
  message: SpritesMessage,
  queries: { sprites: { query: ListSprites, args: ({ props }) => ({ card: props.card }) } },
});

type H = Html.H<SpritesMessage>;

const Tile = (h: H, card: string, sprite: Sprite) =>
  h.div
    .class(
      cn(
        "group/sprite relative flex aspect-square flex-col overflow-hidden rounded-lg border border-border bg-black/30",
      ),
    )
    .children(
      h.div
        .class(cn("flex-1 bg-contain bg-center bg-no-repeat bg-(image:--sprite)"))
        .style({ "--sprite": `url("${spriteUrl(card, sprite)}")` }),
      h.span
        .class(cn("truncate bg-black/45 px-2 py-1 text-center text-xs text-muted-foreground"))
        .attr("title", sprite.name)
        .children(sprite.name),
      h.button
        .class(
          cn(
            "absolute top-1 right-1 rounded-md bg-black/60 p-1 text-muted-foreground opacity-0 transition hover:text-destructive group-hover/sprite:opacity-100 focus:opacity-100",
          ),
        )
        .attrs({ type: "button", "aria-label": `Delete the sprite ${sprite.name}` })
        .on("click", SpritesMessage.ClickedRemove({ sprite: sprite.name }))
        .children(Icon(h, X, "size-4")),
    );

const pictures = "image/png,image/jpeg,image/webp,image/gif,image/avif,image/bmp";

const Picker = (
  h: H,
  label: string,
  hint: string,
  accept: string,
  disabled: boolean,
  sent: (files: ReadonlyArray<File>) => SpritesMessage,
) =>
  h.label
    .class(cn(quietButton, disabled ? "cursor-not-allowed opacity-40" : "cursor-pointer"))
    .attr("title", hint)
    .children(
      Icon(h, accept === pictures ? ImageUp : FileArchive, "size-4"),
      label,
      h.input
        .class(cn("sr-only"))
        .attrs({ type: "file", accept, "aria-label": label })
        .disabled(disabled)
        .value("")
        .on("change", ({ files }) => sent(files)),
    );

const view = SpritesDef.fragment((h, model: SpritesModel) => {
  const sprites = AsyncResult.getOrElse(h.queries.sprites, () => []);
  const name = model.name.trim();
  return Panel(
    h,
    "Sprites",
    "The pictures shown beside the chat, one per expression. SillyTavern reads the same files.",
  ).children(
    sprites.length === 0
      ? h.p
          .class(cn("text-sm text-muted-foreground"))
          .children("No sprites yet. Name one after its expression, such as joy or anger.")
      : h.div
          .class(cn("grid grid-cols-3 gap-2 sm:grid-cols-5"))
          .children(...sprites.map((sprite) => Tile(h, h.props.card, sprite))),
    Note(h, model.error, "error"),
    h.div.class(cn("flex flex-wrap items-center gap-2")).children(
      h.input
        .class(cn(input, "w-40"))
        .attrs({ "aria-label": "Expression", placeholder: "joy, joy-1, …" })
        .value(model.name)
        .on("input", ({ value }) => SpritesMessage.UpdatedName({ text: value })),
      Picker(
        h,
        "Add picture",
        name === "" ? "Name the expression first" : `Upload the sprite ${name}`,
        pictures,
        name === "",
        (files) => SpritesMessage.ChosePicture({ files }),
      ),
      Picker(
        h,
        "Upload zip",
        "A zip of pictures, each named after its expression",
        ".zip",
        false,
        (files) => SpritesMessage.ChosePack({ files }),
      ),
    ),
  );
});

/** The sprites of one character, in its editor: what it has, and what to add. */
export const SpritesNoDeps = SpritesDef.make({
  init: () => ({ name: "", error: "" }),
  update: {
    UpdatedName: ($, { text }) => $.evolve({ name: text, error: "" }),
    ChosePicture: ($, { files }) => {
      const file = files[0];
      const sprite = $.model.name.trim();
      return file === undefined || sprite === ""
        ? $.model
        : $.evolve({ error: "" }).run(UploadSprite.make({ card: $.props.card, sprite, file }));
    },
    ChosePack: ($, { files }) => {
      const file = files[0];
      return file === undefined
        ? $.model
        : $.evolve({ error: "" }).run(UploadSpritePack.make({ card: $.props.card, file }));
    },
    ClickedRemove: ($, { sprite }) =>
      $.evolve({ error: "" }).run(DeleteSprite.make({ card: $.props.card, sprite })),
    SucceededUpload: ($) => $.evolve({ name: "", error: "" }),
    SucceededChange: ($) => $.evolve({ error: "" }),
    FailedChange: ($, { reason }) => $.evolve({ error: reason }),
  },
  view,
});

export const Sprites = SpritesNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ListSprites.layer,
      UploadSprite.layer,
      UploadSpritePack.layer,
      DeleteSprite.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
