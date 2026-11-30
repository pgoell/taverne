import { Component, Query } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Taverne, withReason } from "../../../../api/Taverne.ts";
import { cn } from "../../../../components/ui/cn.ts";
import {
  ListSprites,
  type Sprite as SpriteFile,
  spriteUrl,
} from "../../../../queries/characters/ListSprites.ts";
import { LLM, ReadExpressionSettings } from "./settings.ts";

/** What the chat's last message was classified as, or nothing for no sprite. */
class ClassifyExpression extends Query.Service<ClassifyExpression>()("queries/ClassifyExpression", {
  args: { card: Schema.String, chat: Schema.String, revision: Schema.String },
  success: Schema.NullOr(Schema.String),
  error: Schema.String,
  staleTime: "1 hour",
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat }) =>
        withReason(
          taverne
            .classifyExpression(card, chat, { payload: {} })
            .pipe(Effect.map(({ label }) => label ?? null)),
        );
    }),
  );
}

/**
 * Which file of the label is up. A label with several sprites answers for one
 * of them, picked by the revision the classification was asked at, so each
 * reply shows another of the alternates.
 */
const spread = (revision: string) =>
  [...revision].reduce((sum, letter) => (sum * 31 + (letter.codePointAt(0) ?? 0)) % 65521, 7);

export const shownSprite = (
  sprites: ReadonlyArray<SpriteFile>,
  label: string | null,
  revision: string,
  multiple: boolean,
): SpriteFile | undefined => {
  if (label === null || label === "") return undefined;
  const files = sprites.filter((sprite) => sprite.label === label);
  return multiple ? files[spread(revision) % Math.max(files.length, 1)] : files[0];
};

const SpriteDef = Html.component({
  name: "Sprite",
  props: Schema.Struct({
    card: Schema.String,
    chat: Schema.String,
    revision: Schema.String,
  }),
  model: Schema.Struct({}),
  message: Schema.Never,
  queries: {
    settings: { query: ReadExpressionSettings, args: () => ({}) },
    sprites: { query: ListSprites, args: ({ props }) => ({ card: props.card }) },
    label: {
      query: ClassifyExpression,
      args: ({ props, queries }) => {
        const on = AsyncResult.getOrElse(queries.settings, () => undefined)?.api === LLM;
        const sprites = AsyncResult.getOrElse(queries.sprites, () => []);
        return on && sprites.length > 0
          ? { card: props.card, chat: props.chat, revision: props.revision }
          : undefined;
      },
    },
  },
});

const view = SpriteDef.fragment((h) => {
  const sprites = AsyncResult.getOrElse(h.queries.sprites, () => []);
  const settings = AsyncResult.getOrElse(h.queries.settings, () => undefined);
  const label = AsyncResult.getOrElse(h.queries.label, () => null);
  const shown = shownSprite(sprites, label, h.props.revision, settings?.allowMultiple !== false);
  const stage = settings?.api === LLM && sprites.length > 0;
  return h.div
    .class(
      cn(
        "pointer-events-none relative shrink-0",
        stage && "h-28 bg-linear-to-t from-black/25 to-transparent sm:h-40 xl:h-64",
      ),
    )
    .children(
      shown !== undefined &&
        h.img
          .class(
            cn(
              "absolute bottom-0 left-3 h-full w-auto object-contain object-bottom drop-shadow-[0_6px_24px_rgba(0,0,0,0.65)] sm:left-7",
            ),
          )
          .attrs({
            src: spriteUrl(h.props.card, shown),
            alt: `${h.props.card}, ${shown.label}`,
            draggable: "false",
          }),
    );
});

const SpriteNoDeps = SpriteDef.make({ init: () => ({}), update: ($) => $.model, view });

/**
 * The sprite of the expression the chat's last message was classified as, on
 * a strip between the messages and the composer. There is no visual novel
 * layout to put it in yet, and a sprite over the messages would cover them on
 * a phone, so it stands on its own ground and takes no click.
 */
export const Sprite = SpriteNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ReadExpressionSettings.layer, ListSprites.layer, ClassifyExpression.layer).pipe(
      Layer.provide(Taverne.layer()),
    ),
  ),
);
