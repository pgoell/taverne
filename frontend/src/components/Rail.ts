import { Component } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { BookOpen, House, Plus, Search, Settings } from "lucide";
import { Taverne, thumbnailUrl } from "../api/Taverne.ts";
import { RecentChats } from "../queries/chats/RecentChats.ts";
import { AppRoute, chatUrl } from "../routes.ts";
import { cn } from "./ui/cn.ts";
import { glass } from "./ui/glass.ts";
import { Icon } from "./ui/Icon.ts";

const shown = 8;

const RailLink = <M>(
  h: Html.H<M>,
  options: { readonly href: string; readonly label: string; readonly active: boolean },
) =>
  h.a
    .class(
      cn(
        "flex size-9 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
        options.active && "bg-accent text-foreground",
      ),
    )
    .attrs({ href: options.href, title: options.label, "aria-label": options.label });

const Portrait = <M>(h: Html.H<M>, card: string, active: boolean) =>
  h.a
    .class(
      cn(
        "block size-11 shrink-0 overflow-hidden rounded-full ring-2 ring-border transition hover:ring-primary/60",
        active && "ring-primary",
      ),
    )
    .attrs({ href: chatUrl(card), title: card, "aria-label": card })
    .children(
      h.img
        .class(cn("size-full object-cover"))
        .attrs({ src: thumbnailUrl(card), alt: "", loading: "lazy" }),
    );

const recentCards = (chats: ReadonlyArray<{ readonly card: string }>): ReadonlyArray<string> =>
  [...new Set(chats.map((chat) => chat.card))].slice(0, shown);

/**
 * The narrow column at the window's left edge: home, search and new, the
 * portraits of the characters chatted with most recently, and settings.
 */
export const RailNoDeps = Html.component({
  name: "Rail",
  props: Schema.Struct({ route: AppRoute }),
  model: Schema.Null,
  message: Schema.Never,
  queries: { recent: { query: RecentChats, args: () => ({}) } },
}).make({
  init: () => null,
  update: ($) => $.model,
  view: (h) => {
    const props = h.props;
    const card = props.route._tag === "Chat" ? props.route.params.card : undefined;
    return h.nav
      .class(cn(glass, "flex w-[4.75rem] shrink-0 flex-col items-center gap-3.5 py-3.5"))
      .attr("aria-label", "Main")
      .children(
        h.a
          .class(cn("font-serif text-2xl leading-none"))
          .attrs({ href: AppRoute.print(AppRoute.Home()), "aria-label": "Taverne" })
          .children("T"),
        RailLink(h, {
          href: AppRoute.print(AppRoute.Home()),
          label: "Home",
          active: props.route._tag === "Home",
        }).children(Icon(h, House)),
        RailLink(h, {
          href: AppRoute.print(AppRoute.Home()),
          label: "Search",
          active: false,
        }).children(Icon(h, Search)),
        RailLink(h, {
          href: AppRoute.print(AppRoute.NewCharacter()),
          label: "New character",
          active: props.route._tag === "NewCharacter",
        }).children(Icon(h, Plus)),
        h.div.class(cn("h-px w-7 bg-border")),
        h.div.class(cn("flex min-h-0 flex-col items-center gap-3.5 overflow-y-auto p-1")).children(
          AsyncResult.match(h.queries.recent, {
            onInitial: () => [],
            onFailure: () => [],
            onSuccess: ({ value }) =>
              recentCards(value as ReadonlyArray<{ readonly card: string }>).map((recent) =>
                Portrait(h, recent, recent === card),
              ),
          }),
        ),
        h.div.class(cn("mt-auto flex flex-col items-center gap-2.5")).children(
          RailLink(h, {
            href: AppRoute.print(AppRoute.Worlds({ search: {} })),
            label: "Lorebooks",
            active: props.route._tag === "Worlds",
          }).children(Icon(h, BookOpen)),
          RailLink(h, {
            href: AppRoute.print(AppRoute.Settings()),
            label: "Settings",
            active: props.route._tag === "Settings",
          }).children(Icon(h, Settings)),
        ),
      );
  },
});

export const Rail = RailNoDeps.pipe(
  Component.provide(RecentChats.layer.pipe(Layer.provide(Taverne.layer()))),
);
