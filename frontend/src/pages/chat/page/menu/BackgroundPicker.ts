import { Component } from "@effect/ui";
import { Html, HtmlSubscription } from "@effect/ui/html";
import { Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Check, ImageOff, ImageUp, Trash2, X } from "lucide";
import { Taverne } from "../../../../api/Taverne.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { glass } from "../../../../components/ui/glass.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import { Scene } from "../../../../components/ui/Scene.ts";
import { ListBackgrounds } from "../../../../queries/backgrounds/ListBackgrounds.ts";
import { ChatPageMessage } from "../../actions.ts";
import {
  BackgroundPickerEvents,
  BackgroundPickerMessage,
  DeleteBackground,
  LockBackground,
  UploadBackground,
} from "./actions.ts";
import { backgroundUrl, thumbnailUrl } from "./background.ts";

const BackgroundPickerModel = Schema.Struct({
  removing: Schema.NullOr(Schema.String),
  notice: Schema.String,
});
type BackgroundPickerModel = typeof BackgroundPickerModel.Type;

const PickerDef = Html.component({
  name: "BackgroundPicker",
  props: Schema.Struct({
    card: Schema.String,
    chat: Schema.String,
    locked: Schema.NullOr(Schema.String),
  }),
  model: BackgroundPickerModel,
  message: BackgroundPickerMessage,
  events: BackgroundPickerEvents,
  queries: { backgrounds: { query: ListBackgrounds, args: () => ({}) } },
});

type H = Html.H<BackgroundPickerMessage>;

const tile = cn(
  "group/tile relative aspect-video overflow-hidden rounded-lg border border-border transition-colors",
);

const chosen = cn("border-primary ring-2 ring-primary");

const Badge = (h: H) =>
  h.span
    .class(
      cn(
        "absolute top-1.5 left-1.5 flex size-6 items-center justify-center rounded-full bg-primary text-primary-foreground",
      ),
    )
    .children(Icon(h, Check, "size-4"));

const Caption = (h: H, text: string) =>
  h.span
    .class(
      cn(
        "absolute inset-x-0 bottom-0 truncate bg-gradient-to-t from-black/80 to-transparent px-2 pt-6 pb-1.5 text-left text-xs",
      ),
    )
    .children(text);

/** The tile that leaves the chat on whatever background the app draws. */
const None = (h: H, locked: string | null) =>
  h.button
    .class(cn(tile, "bg-input hover:border-primary/60", locked === null && chosen))
    .attrs({ type: "button", "aria-pressed": locked === null ? "true" : "false" })
    .on("click", BackgroundPickerMessage.ClickedClear())
    .children(
      h.span
        .class(cn("flex size-full flex-col items-center justify-center gap-1.5 text-xs"))
        .children(Icon(h, ImageOff, "size-5 opacity-70"), "No background"),
      locked === null && Badge(h),
    );

const Confirm = (h: H, name: string) =>
  h.div
    .class(
      cn("absolute inset-0 z-10 flex flex-col items-center justify-center gap-2 bg-background/85"),
    )
    .children(
      h.span.class(cn("px-2 text-center text-xs")).children("Delete this background?"),
      h.div
        .class(cn("flex gap-1.5"))
        .children(
          h.button
            .class(
              cn(
                "min-h-8 rounded-md bg-destructive px-3 py-1.5 text-xs font-semibold text-foreground hover:opacity-90",
              ),
            )
            .attr("type", "button")
            .on("click", BackgroundPickerMessage.ClickedRemoveNow({ name }))
            .children("Delete"),
          h.button
            .class(
              cn("min-h-8 rounded-md bg-accent px-3 py-1.5 text-xs font-medium hover:bg-muted"),
            )
            .attr("type", "button")
            .on("click", BackgroundPickerMessage.ClickedKeep())
            .children("Keep"),
        ),
    );

const Tile = (h: H, name: string, locked: string | null, removing: string | null) =>
  h.div.class(cn(tile, "bg-input", name === locked && chosen)).children(
    h.button
      .class(cn("size-full"))
      .attrs({
        type: "button",
        title: `Show this chat on ${name}`,
        "aria-pressed": name === locked ? "true" : "false",
      })
      .on("click", BackgroundPickerMessage.PickedBackground({ name }))
      .children(
        h.img
          .class(cn("size-full object-cover"))
          .attrs({ loading: "lazy", decoding: "async", src: thumbnailUrl(name), alt: "" }),
        Caption(h, name),
      ),
    name === locked && Badge(h),
    h.button
      .class(
        cn(
          "absolute top-1.5 right-1.5 flex size-9 items-center justify-center rounded-md bg-background/70 text-muted-foreground backdrop-blur-xs transition-opacity hover:text-destructive",
          "pointer-fine:opacity-0 pointer-fine:group-hover/tile:opacity-100 pointer-fine:group-focus-within/tile:opacity-100",
        ),
      )
      .attrs({ type: "button", "aria-label": `Delete ${name}`, title: "Delete" })
      .on("click", BackgroundPickerMessage.ClickedRemove({ name }))
      .children(Icon(h, Trash2, "size-4")),
    removing === name && Confirm(h, name),
  );

const Upload = (h: H) =>
  h.label
    .class(
      cn(
        "inline-flex h-9 cursor-pointer items-center gap-2 rounded-md bg-primary px-4 text-sm font-semibold text-primary-foreground transition-colors hover:bg-primary/90",
      ),
    )
    .children(
      Icon(h, ImageUp, "size-4"),
      "Upload a picture",
      h.input
        .class(cn("sr-only"))
        .attrs({ type: "file", accept: "image/png,image/jpeg,image/webp,image/gif" })
        .value("")
        .on("change", ({ files }) => BackgroundPickerMessage.ChoseFiles({ files })),
    );

const Gallery = (
  h: H,
  names: ReadonlyArray<string>,
  locked: string | null,
  removing: string | null,
) =>
  h.div
    .class(cn("grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-4"))
    .children(None(h, locked), ...names.map((name) => Tile(h, name, locked, removing)));

const view = PickerDef.fragment((h, model: BackgroundPickerModel) => {
  const locked = h.props.locked;
  const names = AsyncResult.getOrElse(h.queries.backgrounds, () => []);
  const failed = AsyncResult.isFailure(h.queries.backgrounds);
  return h.div
    .class(cn("fixed inset-0 z-30 flex items-end justify-center sm:items-center"))
    .children(
      h.div
        .class(cn("absolute inset-0 bg-background/70 backdrop-blur-sm"))
        .on("click", BackgroundPickerMessage.ClickedClose()),
      h.div
        .class(
          cn(
            glass,
            "relative flex max-h-[88dvh] w-full flex-col gap-3 rounded-t-2xl rounded-b-none bg-glass-strong p-4 max-sm:border-x-0 max-sm:border-b-0 max-sm:pb-[max(1rem,env(safe-area-inset-bottom))] sm:m-4 sm:max-w-3xl sm:rounded-xl",
          ),
        )
        .attrs({ role: "dialog", "aria-modal": "true", "aria-label": "Background" })
        .children(
          h.div
            .class(cn("flex items-center gap-3"))
            .children(
              h.div
                .class(cn("min-w-0 flex-1 sm:flex sm:items-baseline sm:gap-3"))
                .children(
                  h.h2.class(cn("font-serif text-lg")).children("Background"),
                  h.p
                    .class(cn("truncate text-xs text-muted-foreground"))
                    .children(locked ?? "The character's picture"),
                ),
              h.button
                .class(
                  cn(
                    "ml-auto flex size-10 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-9",
                  ),
                )
                .attrs({ type: "button", "aria-label": "Close", title: "Close" })
                .on("click", BackgroundPickerMessage.ClickedClose())
                .children(Icon(h, X)),
            ),
          failed
            ? h.p
                .class(cn("py-6 text-center text-sm text-destructive"))
                .attr("role", "alert")
                .children("The backgrounds could not be read.")
            : h.div
                .class(cn("-mx-1 flex-1 overflow-y-auto px-1"))
                .children(Gallery(h, names, locked, model.removing)),
          model.notice !== "" &&
            h.p
              .class(cn("rounded-md bg-destructive/15 px-3 py-2 text-sm text-destructive"))
              .attr("role", "alert")
              .children(model.notice),
          h.div
            .class(cn("flex items-center justify-between gap-3 pt-1"))
            .children(
              Upload(h),
              h.span
                .class(cn("text-xs text-muted-foreground"))
                .children(`${names.length} ${names.length === 1 ? "background" : "backgrounds"}`),
            ),
        ),
    );
});

/**
 * The gallery a chat picks its background from: every stored background as a
 * thumbnail, the one this chat is locked to marked, and the file input that
 * adds another. Choosing one locks it to this chat alone.
 */
export const BackgroundPickerNoDeps = PickerDef.make({
  init: () => ({ removing: null, notice: "" }),
  update: {
    PickedBackground: ($, { name }) =>
      $.evolve({ notice: "", removing: null }).run(
        LockBackground.make({ card: $.props.card, chat: $.props.chat, name }),
      ),
    ClickedClear: ($) =>
      $.evolve({ notice: "", removing: null }).run(
        LockBackground.make({ card: $.props.card, chat: $.props.chat, name: null }),
      ),
    ChoseFiles: ($, { files }) => {
      const file = files[0];
      return file === undefined
        ? $.model
        : $.evolve({ notice: "" }).run(
            UploadBackground.make({ card: $.props.card, chat: $.props.chat, file }),
          );
    },
    ClickedRemove: ($, { name }) => $.evolve({ removing: name }),
    ClickedKeep: ($) => $.evolve({ removing: null }),
    ClickedRemoveNow: ($, { name }) =>
      name === $.props.locked
        ? $.evolve({ notice: "", removing: null }).run(
            DeleteBackground.make({ name }),
            LockBackground.make({ card: $.props.card, chat: $.props.chat, name: null }),
          )
        : $.evolve({ notice: "", removing: null }).run(DeleteBackground.make({ name })),
    ClickedClose: ($) => $.emit(BackgroundPickerEvents.RequestedClose()),
    PressedEscape: ($) =>
      $.model.removing === null
        ? $.emit(BackgroundPickerEvents.RequestedClose())
        : $.evolve({ removing: null }),
    ChangedBackground: ($) => $.evolve({ notice: "", removing: null }),
    FailedChange: ($, { reason }) => $.evolve({ notice: reason, removing: null }),
  },
  subscriptions: () => [
    HtmlSubscription.onDocument(
      "keydown",
      ({ key, defaultPrevented }) =>
        key === "Escape" && !defaultPrevented ? BackgroundPickerMessage.PressedEscape() : undefined,
      { preventDefault: true },
    ),
  ],
  view,
});

export const BackgroundPicker = BackgroundPickerNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ListBackgrounds.layer,
      LockBackground.layer,
      UploadBackground.layer,
      DeleteBackground.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);

/**
 * The background this chat alone is shown on, and the picker that chooses it.
 * Both go beside the chat's panel rather than inside it: the picture fills the
 * window over the one the app draws, and the picker covers the window.
 */
export const ChatBackground = (
  h: Html.H<ChatPageMessage>,
  options: {
    readonly card: string;
    readonly chat: string | undefined;
    readonly locked: string | undefined;
    readonly picking: boolean;
  },
) => {
  const { card, chat, locked } = options;
  return [
    locked === undefined ? undefined : Scene(h, backgroundUrl(locked)),
    options.picking && chat !== undefined
      ? BackgroundPicker(h, {
          props: { card, chat, locked: locked ?? null },
          onEmit: { RequestedClose: () => ChatPageMessage.ClosedBackgrounds() },
        })
      : undefined,
  ];
};
