import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { ImagePlus, Loader2 } from "lucide";
import { Sd_Mode } from "../../../../api/generated.ts";
import { Taverne, withReason } from "../../../../api/Taverne.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import { ChatsTag } from "../../../../queries/tags.ts";
import { modeLabels, offered } from "./draw.ts";

const DrawingMessage = UiSchema.TaggedEnum({
  ClickedDraw: {},
  PickedMode: { mode: Sd_Mode },
  SucceededDrawImage: {},
  FailedDrawImage: { reason: Schema.String },
});
type DrawingMessage = typeof DrawingMessage.Type;

/**
 * Draws one picture into the chat. It can take a while, which is why the
 * button spins and the composer says so until it answers.
 */
export class DrawImage extends Command.Service<DrawImage>()("chat/DrawImage", {
  args: { card: Schema.String, chat: Schema.String, mode: Sd_Mode },
  success: DrawingMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, mode }) =>
        withReason(taverne.drawImage(card, chat, { payload: { mode, text: "" } })).pipe(
          Effect.match({
            onSuccess: () => DrawingMessage.SucceededDrawImage(),
            onFailure: (reason) => DrawingMessage.FailedDrawImage({ reason }),
          }),
        );
    }),
  );
}

const DrawingProps = Schema.Struct({
  /** The card of the chat on screen, or nothing in a group's chat, which draws none. */
  card: Schema.NullOr(Schema.String),
  chat: Schema.NullOr(Schema.String),
});

const DrawingModel = Schema.Struct({
  open: Schema.Boolean,
  /** The mode being drawn, while one is. */
  drawing: Schema.NullOr(Sd_Mode),
  notice: Schema.String,
});

const DrawingDef = Html.component({
  name: "Drawing",
  props: DrawingProps,
  model: DrawingModel,
  message: DrawingMessage,
});

const Menu = (h: Html.H<DrawingMessage>) =>
  h.div
    .class(
      cn(
        "absolute right-0 bottom-12 z-20 flex w-52 flex-col rounded-xl border border-border bg-popover p-1 shadow-xl backdrop-blur-xl",
      ),
    )
    .attr("role", "menu")
    .children(
      ...offered.map((mode) =>
        h.button
          .class(cn("rounded-md px-3 py-2 text-left text-sm transition-colors hover:bg-accent"))
          .attrs({ type: "button", role: "menuitem" })
          .on("click", DrawingMessage.PickedMode({ mode }))
          .children(modeLabels[mode]),
      ),
    );

/** What the chat says while a picture is drawn, and what it says when one fails. */
const Notice = (h: Html.H<DrawingMessage>, drawing: Sd_Mode | null, notice: string) =>
  h.p
    .class(
      cn(
        "absolute right-0 bottom-12 z-20 flex w-64 max-w-[70vw] items-center gap-2 rounded-md border border-border bg-popover px-3 py-2 text-xs backdrop-blur-xl",
        notice !== "" && "text-destructive",
      ),
    )
    .attr("role", "status")
    .children(
      drawing !== null && Icon(h, Loader2, "size-4 shrink-0 animate-spin"),
      drawing === null
        ? notice
        : `Drawing ${modeLabels[drawing].toLowerCase()}… this can take a while.`,
    );

const view = DrawingDef.view((h, model) => {
  const drawing = model.drawing;
  const label = drawing !== null ? "Drawing a picture" : "Draw a picture";
  return h.div.class(cn("relative flex", h.props.card === null && "hidden")).children(
    model.open && Menu(h),
    (drawing !== null || model.notice !== "") && Notice(h, drawing, model.notice),
    h.button
      .class(
        cn(
          "flex size-10 shrink-0 items-center justify-center rounded-xl transition-colors hover:bg-accent hover:text-foreground disabled:opacity-40",
          model.open ? "bg-accent text-foreground" : "text-muted-foreground",
        ),
      )
      .attrs({
        type: "button",
        "aria-label": label,
        title: label,
        "aria-expanded": model.open ? "true" : "false",
      })
      .disabled(drawing !== null)
      .on("click", DrawingMessage.ClickedDraw())
      .children(
        drawing === null ? Icon(h, ImagePlus, "size-5") : Icon(h, Loader2, "size-5 animate-spin"),
      ),
  );
});

/**
 * The composer's picture button: the modes it opens, and what it says while
 * the model draws. A prompt of one's own is `/imagine`, which the command
 * input completes like any other command.
 */
export const DrawingNoDeps = DrawingDef.make({
  init: () => ({ open: false, drawing: null, notice: "" }),
  update: {
    ClickedDraw: ($) => $.evolve({ open: (open) => !open, notice: "" }),
    PickedMode: ($, { mode }) => {
      const { card, chat } = $.props;
      if (card === null || chat === null || $.model.drawing !== null)
        return $.evolve({ open: false });
      return $.evolve({ open: false, drawing: mode, notice: "" }).run(
        DrawImage.make({ card, chat, mode }),
      );
    },
    SucceededDrawImage: ($) => $.evolve({ drawing: null, notice: "" }),
    FailedDrawImage: ($, { reason }) => $.evolve({ drawing: null, notice: reason }),
  },
  view,
});

export const Drawing = DrawingNoDeps.pipe(
  Component.provide(Layer.mergeAll(DrawImage.layer).pipe(Layer.provide(Taverne.layer()))),
);

/** The picture button, as the composer places it beside the draft. */
export const DrawPicture = <M>(
  h: Html.H<M>,
  chat: { readonly card: string | null; readonly chat: string | null },
) => Drawing(h, { props: chat });
