import { Command } from "@effect/ui";
import type { Html } from "@effect/ui/html";
import { Effect, Schema } from "effect";
import { ImagePlus, Paperclip, ScanText, X } from "lucide";
import { Attachments_Medium } from "../../../../api/generated.ts";
import { Taverne, uploadOf, withReason } from "../../../../api/Taverne.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import { ChatPageMessage } from "../../actions.ts";

/** A picture waiting to go with the next message, and whether a caption is on its way. */
export const Picture = Schema.Struct({
  url: Schema.String,
  kind: Attachments_Medium,
  captioning: Schema.Boolean,
});
export type Picture = typeof Picture.Type;

/** Where the server serves a stored attachment. */
export const attachmentUrl = (url: string) => `/api${url}`;

/** Keeps a picture in the chat's own picture folder, so a message can carry it. */
export class AttachPicture extends Command.Service<AttachPicture>()("chat/AttachPicture", {
  args: { folder: Schema.String, file: Schema.instanceOf(File) },
  success: ChatPageMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ folder, file }) =>
        uploadOf(file).pipe(
          Effect.flatMap((upload) => withReason(taverne.upload.addMedia(folder, upload))),
          Effect.match({
            onSuccess: (answer) => {
              const { url, type } = Array.isArray(answer) ? answer[0] : answer;
              return ChatPageMessage.AttachedPicture({ url, kind: type });
            },
            onFailure: (reason) => ChatPageMessage.FailedCaption({ url: null, reason }),
          }),
        );
    }),
  );
}

/**
 * Asks a model what the picture holds, and answers the message it makes. A
 * group chat names no card, so `{{char}}` in the template stays unresolved.
 */
export class CaptionPicture extends Command.Service<CaptionPicture>()("chat/CaptionPicture", {
  args: { card: Schema.NullOr(Schema.String), url: Schema.String },
  success: ChatPageMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, url }) =>
        withReason(
          taverne.captionPicture({ payload: { url, ...(card === null ? {} : { card }) } }),
        ).pipe(
          Effect.match({
            onSuccess: ({ text }) => ChatPageMessage.ReceivedCaption({ url, text }),
            onFailure: (reason) => ChatPageMessage.FailedCaption({ url, reason }),
          }),
        );
    }),
  );
}

/** The draft a caption makes: on its own, or under what the person has already written. */
export const drafted = (draft: string, text: string) =>
  draft.trim() === "" ? text : `${draft.trimEnd()}\n${text}`;

/**
 * Whether a caption that came back for `url` still belongs to the picture the
 * composer holds, which is `attached`: a caption for a picture that was since
 * dropped or replaced says nothing about this one and is ignored. A failure
 * that names no picture, which is what a failed upload answers, is always
 * meant for the composer as it stands.
 */
export const stillAttached = (attached: string | undefined, url: string | null): boolean =>
  url === null || attached === url;

type H = Html.H<ChatPageMessage>;

const action = cn(
  "inline-flex h-8 shrink-0 items-center gap-1.5 rounded-full border border-border px-3 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:opacity-40",
);

/**
 * A button that opens the file picker for a picture. The row over the composer
 * carries a labelled one; the phone composer's tray an icon-only one, drawn as
 * a paperclip so that it is not mistaken for the drawing button beside it.
 */
export const AttachButton = (h: H, look: string, label: string | null) =>
  h.label
    .class(cn(look, "cursor-pointer"))
    .attr("title", "Attach a picture")
    .children(
      label === null ? Icon(h, Paperclip, "size-[18px]") : Icon(h, ImagePlus, "size-4"),
      label,
      h.input
        .class(cn("sr-only"))
        .attrs({
          type: "file",
          accept: "image/png,image/jpeg,image/webp,image/gif",
          "aria-label": "Attach a picture",
        })
        .value("")
        .on("change", ({ files }) => ChatPageMessage.ChosePicture({ files })),
    );

/**
 * The row over the composer: a button that attaches a picture, and, once one
 * is attached, the picture itself with the actions over it. Below `sm` the row
 * shows only an attached picture, since the composer's tray holds the button.
 */
export const PictureRow = (h: H, picture: Picture | null, busy: boolean) =>
  h.div
    .class(cn("mx-2 mb-2 flex items-center gap-2 sm:mx-5", picture === null && "max-sm:hidden"))
    .children(
      picture === null
        ? AttachButton(h, action, "Picture")
        : h.div.class(cn("flex min-w-0 items-center gap-2")).children(
            h.img
              .class(cn("size-11 shrink-0 rounded-md object-cover ring-1 ring-border"))
              .attrs({ src: attachmentUrl(picture.url), alt: "The attached picture" }),
            h.button
              .class(cn(action))
              .attrs({ type: "button", title: "Say what the picture holds" })
              .disabled(busy || picture.captioning)
              .on("click", ChatPageMessage.ClickedCaption())
              .children(
                Icon(h, ScanText, "size-4"),
                picture.captioning ? "Captioning…" : "Caption",
              ),
            h.button
              .class(cn(action))
              .attrs({ type: "button", "aria-label": "Remove the picture" })
              .on("click", ChatPageMessage.ClickedDropPicture())
              .children(
                Icon(h, X, "size-4"),
                h.span.class(cn("hidden sm:inline")).children("Remove"),
              ),
          ),
    );
