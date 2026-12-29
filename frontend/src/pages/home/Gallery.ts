import type { Html } from "@effect/ui/html";
import { Maximize2, Pencil, Plus, Star } from "lucide";
import type { Characters_Entry, Chats_RecentChat } from "../../api/generated.ts";
import { pictureUrl, portraitUrl } from "../../api/Taverne.ts";
import { ago, timeOf } from "../../components/ago.ts";
import type { LightboxItem } from "../../components/lightbox/Lightbox.ts";
import { cn } from "../../components/ui/cn.ts";
import { Icon } from "../../components/ui/Icon.ts";
import type { Group } from "../../queries/characters/ListGroups.ts";
import { AppRoute, chatUrl } from "../../routes.ts";
import { GroupCard } from "../characters/GroupCard.ts";
import { Snippet } from "./Snippet.ts";
import { type Chip, chipStyle } from "./tagChips.ts";

/** Responsive card grid shared by characters and groups on the home page. */
export const grid = cn(
  "grid grid-cols-[repeat(auto-fill,minmax(9rem,1fr))] gap-3 sm:grid-cols-[repeat(auto-fill,minmax(10.5rem,1fr))] sm:gap-4",
);

export const button = cn(
  "inline-flex h-9 items-center gap-2 rounded-md px-4 text-sm font-semibold transition-colors",
);

export const smallButton = cn(
  "inline-flex h-7 items-center gap-1.5 rounded-md px-2.5 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
);

const picture = (card: string, version?: number) => ({
  "--picture": `url("${portraitUrl(card, version)}")`,
});

/** The newest chat name and timestamp per character from the recent chats feed. */
export const lastChats = (
  chats: ReadonlyArray<Chats_RecentChat>,
): ReadonlyMap<string, { readonly time: number; readonly chat: string }> => {
  const last = new Map<string, { readonly time: number; readonly chat: string }>();
  for (const chat of chats) {
    const time = timeOf(chat.last_date);
    if (!last.has(chat.card) && !Number.isNaN(time)) {
      last.set(chat.card, { time, chat: chat.name });
    }
  }
  return last;
};

/** Full-resolution image viewer entry for one character card. */
export const lightboxItemOf = (
  character: Characters_Entry,
  chat: string | undefined,
): LightboxItem => ({
  src: pictureUrl(character.stem, character.modified),
  preview: portraitUrl(character.stem, character.modified),
  title: character.name,
  chatHref: chatUrl(character.stem, chat),
  editHref: AppRoute.print(AppRoute.Character({ params: { card: character.stem } })),
});

/** The banner at the top of Home for resuming the most recent chat. */
export const Hero = <M>(
  h: Html.H<M>,
  chat: Chats_RecentChat,
  modified: number | undefined,
  inspect: M,
) =>
  h.section
    .class(
      cn(
        "relative flex min-h-56 shrink-0 items-end gap-6 overflow-hidden rounded-xl bg-cover bg-[center_30%] bg-(image:--picture) p-4 sm:h-64 sm:p-6",
      ),
    )
    .style(picture(chat.card, modified))
    .children(
      h.div.class(cn("absolute inset-0 bg-linear-to-r from-background from-30% to-background/30")),
      h.button
        .class(
          cn(
            "group/hero relative hidden aspect-[2/3] w-36 shrink-0 cursor-zoom-in overflow-hidden rounded-lg bg-cover bg-center bg-(image:--picture) shadow-2xl shadow-black/60 sm:block",
          ),
        )
        .style(picture(chat.card, modified))
        .attrs({
          type: "button",
          "aria-label": `View image of ${chat.card}`,
          title: "View full image",
        })
        .on("click", inspect)
        .children(
          h.span
            .class(
              cn(
                "absolute right-2 bottom-2 flex size-7 items-center justify-center rounded-full bg-black/55 text-foreground opacity-0 transition-opacity group-hover/hero:opacity-100",
              ),
            )
            .children(Icon(h, Maximize2, "size-3.5")),
        ),
      h.div
        .class(cn("relative min-w-0"))
        .children(
          h.p
            .class(cn("text-xs text-muted-foreground"))
            .children(
              [
                "Continue",
                ago(chat.last_date),
                `${chat.messages} ${chat.messages === 1 ? "message" : "messages"}`,
              ]
                .filter((part) => part !== "")
                .join(" · "),
            ),
          h.h1.class(cn("mt-1 mb-2 font-serif text-3xl sm:text-4xl")).children(chat.card),
          h.p
            .class(cn("mb-4 line-clamp-2 max-w-xl leading-relaxed text-foreground/85"))
            .children(...Snippet(h, chat.last_message)),
          h.a
            .class(cn(button, "bg-primary text-primary-foreground hover:bg-primary/90"))
            .attr("href", chatUrl(chat.card, chat.name))
            .children("Continue chat"),
        ),
    );

/** One character card in the home gallery, with chat, edit, and full-image actions. */
export const CharacterCard = <M>(
  h: Html.H<M>,
  character: Characters_Entry,
  recent: { readonly time: string; readonly chat: string | undefined },
  chips: ReadonlyArray<Chip>,
  onInspect: M,
) =>
  h.div
    .class(
      cn(
        "card-cv group relative aspect-[2/3] overflow-hidden rounded-xl border border-border bg-muted transition hover:-translate-y-0.5 hover:border-primary/50 hover:shadow-xl hover:shadow-black/40",
      ),
    )
    .children(
      h.img.class(cn("absolute inset-0 size-full object-cover")).attrs({
        loading: "lazy",
        decoding: "async",
        src: portraitUrl(character.stem, character.modified),
        alt: "",
      }),
      h.a.class(cn("absolute inset-0")).attrs({
        href: chatUrl(character.stem, recent.chat),
        "aria-label": `Chat with ${character.name}`,
      }),
      h.div
        .class(
          cn(
            "absolute top-2.5 left-2.5 flex items-center gap-1.5 transition-opacity pointer-fine:opacity-0 pointer-fine:group-hover:opacity-100 focus-within:opacity-100",
          ),
        )
        .children(
          h.a
            .class(
              cn(
                "flex size-7 items-center justify-center rounded-full bg-black/55 text-foreground transition-colors hover:bg-black/80",
              ),
            )
            .attrs({
              href: AppRoute.print(AppRoute.Character({ params: { card: character.stem } })),
              "aria-label": `Edit ${character.name}`,
              title: "Edit",
            })
            .children(Icon(h, Pencil, "size-3.5")),
          h.button
            .class(
              cn(
                "flex size-7 items-center justify-center rounded-full bg-black/55 text-foreground transition-colors hover:bg-black/80",
              ),
            )
            .attrs({
              type: "button",
              "aria-label": `View image of ${character.name}`,
              title: "View image",
            })
            .on("click", onInspect)
            .children(Icon(h, Maximize2, "size-3.5")),
        ),
      character.fav &&
        h.span
          .class(
            cn(
              "pointer-events-none absolute top-2.5 right-2.5 flex size-7 items-center justify-center rounded-full bg-black/45 text-dialogue",
            ),
          )
          .attr("aria-label", "Favourite")
          .children(Icon(h, Star, "size-3.5 fill-current")),
      h.div
        .class(
          cn(
            "pointer-events-none absolute inset-x-0 bottom-0 bg-linear-to-b from-transparent to-background/95 px-3 pt-12 pb-3",
          ),
        )
        .children(
          h.span.class(cn("block truncate font-serif text-lg")).children(character.name),
          chips.length > 0 &&
            h.span
              .class(cn("mt-1 flex gap-1 overflow-hidden"))
              .children(
                ...chips
                  .slice(0, 3)
                  .map((chip) =>
                    h.span
                      .class(
                        cn(
                          "truncate rounded-full bg-black/50 px-1.5 py-px text-[10px] leading-4 text-foreground/90",
                        ),
                      )
                      .style(chipStyle(chip))
                      .children(chip.name),
                  ),
              ),
          recent.time !== "" &&
            h.span
              .class(cn("mt-0.5 block truncate text-xs text-muted-foreground"))
              .children(`Chatted ${recent.time}`),
        ),
    );

/** The groups section below characters on the home page. */
export const Groups = <M>(h: Html.H<M>, groups: ReadonlyArray<Group>) =>
  h.section.children(
    h.div.class(cn("mb-3 flex flex-wrap items-center gap-2")).children(
      h.h2.class(cn("text-base font-semibold")).children("Groups"),
      h.span.class(cn("text-sm text-muted-foreground")).children(String(groups.length)),
      h.a
        .class(smallButton)
        .attr("href", AppRoute.print(AppRoute.NewGroup()))
        .children(Icon(h, Plus, "size-3.5"), "New group"),
    ),
    groups.length > 0 &&
      h.div.class(cn(grid)).children(...groups.map((group) => GroupCard(h, group))),
  );
