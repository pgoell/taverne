import type { Html } from "@effect/ui/html";
import { cn } from "./ui/cn.ts";

const pattern = /(\*[^*]+\*|"[^"]+")/g;

/**
 * A line of roleplay text as a preview: `*actions*` in muted italics and
 * `"speech"` in the dialogue colour, bold and underline marks dropped, everything
 * else as typed.
 */
export const Snippet = <M>(h: Html.H<M>, text: string) =>
  text
    .replace(/\*\*|__/g, "")
    .split(pattern)
    .filter((part) => part !== "")
    .map((part) =>
      part.startsWith("*")
        ? h.em.class(cn("text-emphasis")).children(part.slice(1, -1))
        : part.startsWith('"')
          ? h.span.class(cn("text-dialogue")).children(part)
          : part,
    );
