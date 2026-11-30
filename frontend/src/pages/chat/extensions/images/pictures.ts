import type { Html } from "@effect/ui/html";
import { cn } from "../../../../components/ui/cn.ts";
import type { Message } from "../../messages/Message.ts";

/** The pictures a message carries, by the URL the attachment routes serve. */
const pictures = (message: Message): ReadonlyArray<{ url: string; title: string }> =>
  (message.extra?.media ?? [])
    .filter((media) => (media.type ?? "image") === "image")
    .map((media) => ({ url: media.url, title: media.title ?? "" }));

/**
 * The pictures of a message, each inline under its text, with the prompt a
 * generated one was drawn from behind a tap.
 *
 * The prompt is a `details`, so a long one stays out of the way and the
 * message itself keeps no state for it.
 */
export const Pictures = <M>(h: Html.H<M>, message: Message) => {
  const found = pictures(message);
  if (found.length === 0) return undefined;
  const prompt = found[0]?.title ?? "";
  return h.div
    .class(cn("mt-3 flex flex-col gap-2"))
    .children(
      ...found.map((picture) =>
        h.img
          .class(
            cn("max-h-[60vh] w-full rounded-lg border border-border object-contain sm:max-w-md"),
          )
          .attrs({ src: `/api${picture.url}`, alt: picture.title, loading: "lazy" }),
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
