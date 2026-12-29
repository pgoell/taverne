import type { Html } from "@effect/ui/html";
import { cn } from "../../../../components/ui/cn.ts";
import { ChatPageMessage } from "../../actions.ts";
import type { Message } from "../../messages/Message.ts";

/** The pictures a message carries, by the URL the attachment routes serve. */
const pictures = (message: Message): ReadonlyArray<{ url: string; title: string }> =>
  (message.extra?.media ?? [])
    .filter((media) => (media.type ?? "image") === "image")
    .map((media) => ({ url: media.url, title: media.title ?? "" }));

/**
 * The pictures of a message, each inline under its text, clickable to view
 * full-size, with the prompt a generated one was drawn from behind a tap.
 */
export const Pictures = (h: Html.H<ChatPageMessage>, message: Message) => {
  const found = pictures(message);
  if (found.length === 0) return undefined;
  const prompt = found[0]?.title ?? "";
  const items = found.map((picture) => ({
    src: `/api${picture.url}`,
    title: message.name,
    ...(picture.title === "" ? {} : { subtitle: picture.title }),
  }));
  return h.div.class(cn("mt-3 flex flex-col gap-2")).children(
    ...found.map((picture, index) =>
      h.button
        .class(cn("block max-w-full cursor-zoom-in self-start overflow-hidden rounded-lg"))
        .attrs({
          type: "button",
          "aria-label": picture.title || "View attached picture",
          title: "View full image",
        })
        .on("click", ChatPageMessage.ClickedInspectImage({ state: { items, index } }))
        .children(
          h.img
            .class(
              cn(
                "max-h-[60vh] w-auto max-w-full rounded-lg border border-border object-contain sm:max-w-md",
              ),
            )
            .attrs({
              loading: "lazy",
              decoding: "async",
              src: `/api${picture.url}`,
              alt: picture.title,
            }),
        ),
    ),
    prompt !== "" &&
      h.details
        .class(cn("text-xs text-muted-foreground"))
        .children(
          h.summary
            .class(cn("cursor-pointer rounded-md px-1 underline-offset-2 hover:underline"))
            .children("The prompt"),
          h.p.class(cn("mt-1 rounded-md bg-black/25 p-2 break-words")).children(prompt),
        ),
  );
};
