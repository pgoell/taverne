import type { Html } from "@effect/ui/html";
import { pictureUrl } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { glass } from "../../../components/ui/glass.ts";
import type { Character } from "../../../queries/characters/ReadCharacter.ts";

const Row = <M>(h: Html.H<M>, label: string, value: string) =>
  h.div
    .class(cn("flex items-center justify-between gap-4 text-sm"))
    .children(
      h.span.class(cn("text-muted-foreground")).children(label),
      h.span.class(cn("truncate")).children(value),
    );

/** The right column of a chat: the character's portrait, tags and what is linked to it. */
export const CharacterPanel = <M>(
  h: Html.H<M>,
  options: {
    readonly card: string;
    readonly character: Character | undefined;
    readonly messages: number;
  },
) =>
  h.aside
    .class(cn(glass, "hidden w-[21rem] shrink-0 flex-col gap-4 overflow-y-auto p-4 xl:flex"))
    .attr("aria-label", "Character")
    .children(
      h.div
        .class(
          cn(
            "relative aspect-[2/3] w-full shrink-0 overflow-hidden rounded-lg bg-muted bg-cover bg-center bg-(image:--picture) shadow-2xl shadow-black/50",
          ),
        )
        .style({ "--picture": `url("${pictureUrl(options.card)}")` })
        .children(
          h.div
            .class(
              cn(
                "absolute inset-x-0 bottom-0 bg-linear-to-b from-transparent to-background/95 px-4 pt-16 pb-4",
              ),
            )
            .children(
              h.h2
                .class(cn("font-serif text-2xl"))
                .children(options.character?.name ?? options.card),
            ),
        ),
      options.character !== undefined &&
        options.character.description !== "" &&
        h.p
          .class(cn("line-clamp-4 text-sm leading-relaxed text-muted-foreground"))
          .children(options.character.description),
      options.character !== undefined &&
        options.character.tags.length > 0 &&
        h.div
          .class(cn("flex flex-wrap gap-1.5"))
          .children(
            ...options.character.tags.map((tag) =>
              h.span
                .class(cn("rounded-full bg-muted px-2.5 py-0.5 text-xs text-muted-foreground"))
                .children(tag),
            ),
          ),
      h.div
        .class(cn("mt-1 flex flex-col gap-2.5 border-t border-border pt-4"))
        .children(
          Row(h, "Messages", String(options.messages)),
          Row(h, "World info", options.character?.world || "None"),
        ),
    );
