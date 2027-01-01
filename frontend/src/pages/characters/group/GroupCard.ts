import type { Html } from "@effect/ui/html";
import { Pencil, Users } from "lucide";
import { portraitUrl } from "../../../api/Taverne.ts";
import { ago } from "../../../components/ago/ago.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import type { Group } from "../../../queries/characters/ListGroups.ts";
import { stemOf } from "../../../queries/chats/Owner.ts";
import { AppRoute, groupChatUrl } from "../../../routes.ts";

const picture = (card: string) => ({ "--picture": `url("${portraitUrl(card)}")` });

/** A group in the gallery: its members' portraits tiled, opening its chat on a click. */
export const GroupCard = <M>(h: Html.H<M>, group: Group) =>
  h.div
    .class(
      cn(
        "group relative aspect-[2/3] overflow-hidden rounded-xl border border-border bg-muted transition has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-ring hover:border-primary/50 hover:shadow-xl hover:shadow-black/40 pointer-fine:hover:-translate-y-0.5",
      ),
    )
    .children(
      h.div
        .class(cn("absolute inset-0 grid grid-cols-2 grid-rows-2 gap-px"))
        .children(
          ...group.members
            .slice(0, 4)
            .map((file, at, shown) =>
              h.div
                .class(
                  cn(
                    "bg-cover bg-top bg-(image:--picture)",
                    shown.length === 1 && "col-span-2 row-span-2",
                    shown.length === 2 && "row-span-2",
                    shown.length === 3 && at === 0 && "row-span-2",
                  ),
                )
                .style(picture(stemOf(file))),
            ),
        ),
      h.a
        .class(cn("absolute inset-0"))
        .attrs({ href: groupChatUrl(group.id), "aria-label": `Chat with ${group.name}` }),
      h.a
        .class(
          cn(
            "absolute top-2 left-2 flex size-8 items-center justify-center rounded-full bg-black/50 text-foreground backdrop-blur-xs transition-opacity sm:top-2.5 sm:left-2.5 sm:size-7 pointer-fine:opacity-0 pointer-fine:group-hover:opacity-100 focus-visible:opacity-100 hover:bg-black/75",
          ),
        )
        .attrs({
          href: AppRoute.print(AppRoute.Group({ params: { group: group.id } })),
          "aria-label": `Edit ${group.name}`,
          title: "Edit",
        })
        .children(Icon(h, Pencil, "size-3.5")),
      h.span
        .class(
          cn(
            "pointer-events-none absolute top-2.5 right-2.5 flex items-center gap-1 rounded-full bg-black/55 px-2 py-0.5 text-xs",
          ),
        )
        .children(Icon(h, Users, "size-3"), String(group.members.length)),
      h.div
        .class(
          cn(
            "pointer-events-none absolute inset-x-0 bottom-0 bg-linear-to-b from-transparent to-background/95 px-3 pt-12 pb-3",
          ),
        )
        .children(
          h.span.class(cn("block truncate font-serif text-lg")).children(group.name),
          h.span
            .class(cn("block truncate text-xs text-muted-foreground"))
            .children(group.lastChat === null ? "Group" : `Chatted ${ago(group.lastChat)}`),
        ),
    );
