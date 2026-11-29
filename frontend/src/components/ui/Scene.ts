import type { Html } from "@effect/ui/html";
import { cn } from "./cn.ts";

/**
 * The picture behind the whole window, blurred and dimmed under a vignette,
 * that the glass panels sit on. Without a picture it is the plain background.
 */
export const Scene = <M>(h: Html.H<M>, picture: string | undefined) =>
  h.div
    .class(cn("pointer-events-none fixed inset-0 -z-10 overflow-hidden"))
    .children(
      picture !== undefined &&
        h.div
          .class(cn("scene absolute -inset-8 bg-cover bg-center bg-(image:--picture)"))
          .style({ "--picture": `url("${picture}")` }),
      h.div.class(cn("absolute inset-0 bg-radial from-transparent from-40% to-background/80")),
    );
