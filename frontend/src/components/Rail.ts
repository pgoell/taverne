import { Component } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { BookOpen, Flame, House, Plus, Search, Settings, UserRound, WandSparkles } from "lucide";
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

const Portrait = <M>(h: Html.H<M>, card: string, chat: string, active: boolean) =>
  h.a
    .class(
      cn(
        "block size-11 shrink-0 overflow-hidden rounded-full ring-2 ring-border transition hover:ring-primary/60",
        active && "ring-primary",
      ),
    )
    .attrs({ href: chatUrl(card, chat), title: card, "aria-label": card })
    .children(
      h.img
        .class(cn("size-full object-cover object-top"))
        .attrs({ loading: "lazy", decoding: "async", src: thumbnailUrl(card), alt: "" }),
    );

const recentCards = (
  chats: ReadonlyArray<{ readonly card: string; readonly name: string }>,
): ReadonlyArray<{ readonly card: string; readonly chat: string }> => {
  const seen = new Set<string>();
  const out: Array<{ readonly card: string; readonly chat: string }> = [];
  for (const entry of chats) {
    if (seen.has(entry.card)) continue;
    seen.add(entry.card);
    out.push({ card: entry.card, chat: entry.name });
    if (out.length >= shown) break;
  }
  return out;
};

/**
 * The narrow column at the window's left edge: home, search and new, the portraits of
 * the characters chatted with most recently, lorebooks and settings. On a
 * phone it is a bar along the bottom, without the portraits.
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
    const inChat = props.route._tag === "Chat" || props.route._tag === "GroupChat";
    return h.nav
      .class(
        cn(
          glass,
          "flex min-h-14 shrink-0 items-center justify-around px-2 pb-[env(safe-area-inset-bottom)] md:h-auto md:w-[4.75rem] md:flex-col md:justify-start md:gap-3.5 md:px-0 md:py-3.5",
          inChat && "max-md:hidden",
        ),
      )
      .attr("aria-label", "Main")
      .children(
        h.a
          .class(cn("hidden font-serif text-2xl leading-none md:block"))
          .attrs({ href: AppRoute.print(AppRoute.Home()), "aria-label": "Taverne" })
          .children("T"),
        RailLink(h, {
          href: AppRoute.print(AppRoute.Home()),
          label: "Home",
          active: props.route._tag === "Home",
        }).children(Icon(h, House)),
        RailLink(h, {
          href: AppRoute.print(AppRoute.Discover()),
          label: "Discover",
          active: props.route._tag === "Discover",
        }).children(Icon(h, Flame)),
        RailLink(h, {
          href: AppRoute.print(AppRoute.Search({ search: {} })),
          label: "Search",
          active: props.route._tag === "Search",
        }).children(Icon(h, Search)),
        RailLink(h, {
          href: AppRoute.print(AppRoute.NewCharacter()),
          label: "New character",
          active: props.route._tag === "NewCharacter",
        }).children(Icon(h, Plus)),
        RailLink(h, {
          href: AppRoute.print(AppRoute.Assistant({ search: {} })),
          label: "Assistant",
          active: props.route._tag === "Assistant",
        }).children(Icon(h, WandSparkles)),
        h.div.class(cn("hidden h-px w-7 bg-border md:block")),
        h.div
          .class(cn("hidden min-h-0 flex-col items-center gap-3.5 overflow-y-auto p-1 md:flex"))
          .children(
            AsyncResult.match(h.queries.recent, {
              onInitial: () => [],
              onFailure: () => [],
              onSuccess: ({ value }) =>
                recentCards(value).map(({ card: recent, chat }) =>
                  Portrait(h, recent, chat, recent === card),
                ),
            }),
          ),
        h.div
          .class(cn("contents md:mt-auto md:flex md:flex-col md:items-center md:gap-2.5"))
          .children(
            RailLink(h, {
              href: AppRoute.print(AppRoute.Settings({ search: { section: "personas" } })),
              label: "Personas",
              active: props.route._tag === "Settings" && props.route.search.section === "personas",
            }).children(Icon(h, UserRound)),
            RailLink(h, {
              href: AppRoute.print(AppRoute.Worlds({ search: {} })),
              label: "Lorebooks",
              active: props.route._tag === "Worlds",
            }).children(Icon(h, BookOpen)),
            RailLink(h, {
              href: AppRoute.print(AppRoute.Settings()),
              label: "Settings",
              active: props.route._tag === "Settings" && props.route.search.section !== "personas",
            }).children(Icon(h, Settings)),
          ),
      );
  },
});

export const Rail = RailNoDeps.pipe(
  Component.provide(RecentChats.layer.pipe(Layer.provide(Taverne.layer()))),
);
