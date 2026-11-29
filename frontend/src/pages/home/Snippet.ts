import type { Html } from "@effect/ui/html";
import { cn } from "../../components/ui/cn.ts";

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
    .map((part, index) =>
      index % 2 === 0
        ? part
        : part.startsWith("*")
          ? h.em.class(cn("text-emphasis")).children(part.slice(1, -1))
          : h.span.class(cn("text-dialogue")).children(part),
    )
    .filter((part) => part !== "");
