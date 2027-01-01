import { Component, UiSchema } from "@effect/ui";
import { Html, HtmlSubscription } from "@effect/ui/html";
import { Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import {
  BookOpen,
  Flame,
  House,
  type IconNode,
  LayoutGrid,
  Plus,
  Search,
  Settings,
  UserRound,
  Users,
  WandSparkles,
  X,
} from "lucide";
import { Taverne, thumbnailUrl } from "../api/Taverne.ts";
import { RecentChats } from "../queries/chats/RecentChats.ts";
import { AppRoute, chatUrl } from "../routes.ts";
import { cn } from "./ui/cn.ts";
import { Icon } from "./ui/Icon.ts";

const shown = 8;

const RailMessage = UiSchema.TaggedEnum({
  ToggledMore: {},
  ClosedMore: {},
});
type RailMessage = typeof RailMessage.Type;

type H = Html.H<RailMessage>;

const RailLink = (
  h: H,
  options: { readonly href: string; readonly label: string; readonly active: boolean },
) =>
  h.a
    .class(
      cn(
        "flex size-9 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring",
        options.active && "bg-primary/15 text-primary",
      ),
    )
    .attrs({
      href: options.href,
      title: options.label,
      "aria-label": options.label,
      ...(options.active ? { "aria-current": "page" } : {}),
    });

const MobileTab = (
  h: H,
  options: {
    readonly href: string;
    readonly icon: IconNode;
    readonly label: string;
    readonly active: boolean;
  },
) =>
  h.a
    .class(
      cn(
        "flex min-h-12 flex-1 flex-col items-center justify-center gap-0.5 rounded-xl px-1 py-1 text-[10px] font-medium transition-colors focus-visible:ring-2 focus-visible:ring-ring",
        options.active ? "text-primary" : "text-muted-foreground hover:text-foreground",
      ),
    )
    .attrs({
      href: options.href,
      ...(options.active ? { "aria-current": "page" } : {}),
    })
    .on("click", RailMessage.ClosedMore())
    .children(
      h.span
        .class(
          cn(
            "flex h-7 w-11 items-center justify-center rounded-full transition-colors",
            options.active && "bg-primary/15",
          ),
        )
        .children(Icon(h, options.icon, "size-[18px]")),
      h.span.class(cn("truncate leading-none")).children(options.label),
    );

const SheetLink = (
  h: H,
  options: {
    readonly href: string;
    readonly icon: IconNode;
    readonly label: string;
    readonly hint: string;
    readonly active: boolean;
  },
) =>
  h.a
    .class(
      cn(
        "flex min-h-12 items-center gap-3 rounded-xl border px-3.5 py-2.5 transition-colors focus-visible:ring-2 focus-visible:ring-ring",
        options.active
          ? "border-primary/40 bg-primary/15 text-foreground"
          : "border-border bg-black/15 text-foreground hover:bg-accent",
      ),
    )
    .attrs({
      href: options.href,
      ...(options.active ? { "aria-current": "page" } : {}),
    })
    .on("click", RailMessage.ClosedMore())
    .children(
      h.span
        .class(
          cn(
            "flex size-9 shrink-0 items-center justify-center rounded-lg",
            options.active ? "bg-primary/20 text-primary" : "bg-muted text-muted-foreground",
          ),
        )
        .children(Icon(h, options.icon, "size-4.5")),
      h.span
        .class(cn("min-w-0 flex-1"))
        .children(
          h.span.class(cn("block truncate text-sm font-medium")).children(options.label),
          h.span.class(cn("block truncate text-xs text-muted-foreground")).children(options.hint),
        ),
    );

const Portrait = (h: H, card: string, chat: string, active: boolean) =>
  h.a
    .class(
      cn(
        "block size-11 shrink-0 overflow-hidden rounded-full ring-2 ring-border transition hover:ring-primary/60 focus-visible:ring-2 focus-visible:ring-ring",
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

const isMoreRoute = (route: AppRoute): boolean =>
  route._tag === "NewCharacter" ||
  route._tag === "NewGroup" ||
  route._tag === "Character" ||
  route._tag === "Group" ||
  route._tag === "Worlds" ||
  route._tag === "Settings";

/** Horizontal recent-chats strip shown on phones where the desktop portrait rail is hidden. */
export const RecentStrip = <M>(
  h: Html.H<M>,
  entries: ReadonlyArray<{ readonly card: string; readonly name: string; readonly chat: string }>,
  options?: { readonly title?: string; readonly onPick?: M; readonly flush?: string },
) =>
  h.section
    .class(cn("flex shrink-0 flex-col gap-2"))
    .attr("aria-label", "Recent chats")
    .children(
      h.h2
        .class(cn("text-[11px] font-semibold tracking-wider text-muted-foreground uppercase"))
        .children(options?.title ?? "Recent chats"),
      h.div
        .class(
          cn(
            "flex gap-3 overflow-x-auto pb-0.5 scrollbar-none",
            options?.flush ?? "-mx-3.5 px-3.5",
          ),
        )
        .children(
          ...entries.map((entry) => {
            const link = h.a
              .class(cn("flex w-14 shrink-0 flex-col items-center gap-1 text-center"))
              .attrs({ href: chatUrl(entry.card, entry.chat), "aria-label": entry.name })
              .children(
                h.img
                  .class(cn("size-12 rounded-full object-cover object-top ring-2 ring-border"))
                  .attrs({
                    loading: "lazy",
                    decoding: "async",
                    src: thumbnailUrl(entry.card),
                    alt: "",
                  }),
                h.span
                  .class(cn("w-full truncate text-[11px] text-muted-foreground"))
                  .children(entry.name),
              );
            return options?.onPick === undefined ? link : link.on("click", options.onPick);
          }),
        ),
    );

const MoreSheet = (
  h: H,
  route: AppRoute,
  recents: ReadonlyArray<{ readonly card: string; readonly chat: string }>,
) =>
  h.div.class(cn("md:hidden")).children(
    h.div
      .class(cn("fixed inset-0 z-30 bg-black/55 backdrop-blur-xs"))
      .on("click", RailMessage.ClosedMore())
      .children(),
    h.div
      .class(
        cn(
          "fixed inset-x-0 bottom-0 z-40 flex max-h-[82dvh] flex-col gap-3 overflow-y-auto rounded-t-2xl border-t border-border bg-popover px-4 pt-2.5 pb-[max(1rem,env(safe-area-inset-bottom))] shadow-2xl backdrop-blur-xl",
        ),
      )
      .attrs({ role: "dialog", "aria-label": "Navigation menu" })
      .children(
        h.div
          .class(cn("mx-auto h-1 w-9 shrink-0 rounded-full bg-border"))
          .attr("aria-hidden", "true"),
        h.div.class(cn("flex items-center justify-between gap-2")).children(
          h.span.class(cn("font-serif text-lg font-medium")).children("More"),
          h.button
            .class(
              cn(
                "flex size-9 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
              ),
            )
            .attrs({ type: "button", "aria-label": "Close menu" })
            .on("click", RailMessage.ClosedMore())
            .children(Icon(h, X, "size-4")),
        ),
        recents.length > 0 &&
          RecentStrip(
            h,
            recents.map((r) => ({ card: r.card, name: r.card, chat: r.chat })),
            { onPick: RailMessage.ClosedMore(), flush: "-mx-4 px-4" },
          ),
        h.div.class(cn("flex flex-col gap-2")).children(
          SheetLink(h, {
            href: AppRoute.print(AppRoute.NewCharacter()),
            icon: Plus,
            label: "New character",
            hint: "Create a character card from scratch",
            active: route._tag === "NewCharacter",
          }),
          SheetLink(h, {
            href: AppRoute.print(AppRoute.NewGroup()),
            icon: Users,
            label: "New group",
            hint: "Chat with multiple characters together",
            active: route._tag === "NewGroup",
          }),
          SheetLink(h, {
            href: AppRoute.print(AppRoute.Settings({ search: { section: "personas" } })),
            icon: UserRound,
            label: "Personas",
            hint: "Manage identities you write as",
            active: route._tag === "Settings" && route.search.section === "personas",
          }),
          SheetLink(h, {
            href: AppRoute.print(AppRoute.Worlds({ search: {} })),
            icon: BookOpen,
            label: "Lorebooks",
            hint: "World info entries injected into prompts",
            active: route._tag === "Worlds",
          }),
          SheetLink(h, {
            href: AppRoute.print(AppRoute.Settings()),
            icon: Settings,
            label: "Settings",
            hint: "Connection, generation, prompts, and extensions",
            active: route._tag === "Settings" && route.search.section !== "personas",
          }),
        ),
      ),
  );

/**
 * The narrow column at the window's left edge on desktop, and a labelled
 * five-slot bottom navigation bar with a More sheet on phones.
 */
export const RailNoDeps = Html.component({
  name: "Rail",
  props: Schema.Struct({ route: AppRoute }),
  model: Schema.Struct({ moreOpen: Schema.Boolean }),
  message: RailMessage,
  queries: { recent: { query: RecentChats, args: () => ({}) } },
}).make({
  init: () => ({ moreOpen: false }),
  update: {
    ToggledMore: ($) => $.evolve({ moreOpen: (open) => !open }),
    ClosedMore: ($) => ($.model.moreOpen ? $.evolve({ moreOpen: false }) : $.model),
  },
  subscriptions: ({ model }) =>
    model.moreOpen
      ? [
          HtmlSubscription.onDocument(
            "keydown",
            ({ key, defaultPrevented }) =>
              key === "Escape" && !defaultPrevented ? RailMessage.ClosedMore() : undefined,
            { preventDefault: true },
          ),
        ]
      : [],
  view: (h, model) => {
    const props = h.props;
    const card = props.route._tag === "Chat" ? props.route.params.card : undefined;
    const inChat = props.route._tag === "Chat" || props.route._tag === "GroupChat";
    const recents = AsyncResult.match(h.queries.recent, {
      onInitial: () => [],
      onFailure: () => [],
      onSuccess: ({ value }) => recentCards(value),
    });
    const moreActive = model.moreOpen || isMoreRoute(props.route);

    return h.div.class(cn("contents")).children(
      model.moreOpen && !inChat && MoreSheet(h, props.route, recents),
      h.nav
        .class(
          cn(
            "flex shrink-0 items-center border-t border-border bg-glass-strong/95 px-1.5 pt-1 pb-[max(0.25rem,env(safe-area-inset-bottom))] backdrop-blur-xl md:h-auto md:w-[4.75rem] md:flex-col md:justify-start md:gap-3.5 md:px-0 md:py-3.5 md:backdrop-blur-none",
            "md:rounded-xl md:border md:border-border md:bg-glass",
            inChat && "max-md:hidden",
          ),
        )
        .attr("aria-label", "Main")
        .children(
          h.div.class(cn("flex w-full items-center gap-0.5 md:hidden")).children(
            MobileTab(h, {
              href: AppRoute.print(AppRoute.Home()),
              icon: House,
              label: "Home",
              active: props.route._tag === "Home" && !model.moreOpen,
            }),
            MobileTab(h, {
              href: AppRoute.print(AppRoute.Discover()),
              icon: Flame,
              label: "Discover",
              active: props.route._tag === "Discover" && !model.moreOpen,
            }),
            MobileTab(h, {
              href: AppRoute.print(AppRoute.Search({ search: {} })),
              icon: Search,
              label: "Search",
              active: props.route._tag === "Search" && !model.moreOpen,
            }),
            MobileTab(h, {
              href: AppRoute.print(AppRoute.Assistant({ search: {} })),
              icon: WandSparkles,
              label: "Assistant",
              active: props.route._tag === "Assistant" && !model.moreOpen,
            }),
            h.button
              .class(
                cn(
                  "flex min-h-12 flex-1 flex-col items-center justify-center gap-0.5 rounded-xl px-1 py-1 text-[10px] font-medium transition-colors focus-visible:ring-2 focus-visible:ring-ring",
                  moreActive ? "text-primary" : "text-muted-foreground hover:text-foreground",
                ),
              )
              .attrs({
                type: "button",
                "aria-label": "More navigation",
                "aria-expanded": model.moreOpen ? "true" : "false",
              })
              .on("click", RailMessage.ToggledMore())
              .children(
                h.span
                  .class(
                    cn(
                      "flex h-7 w-11 items-center justify-center rounded-full transition-colors",
                      moreActive && "bg-primary/15",
                    ),
                  )
                  .children(Icon(h, LayoutGrid, "size-[18px]")),
                h.span.class(cn("truncate leading-none")).children("More"),
              ),
          ),
          h.div.class(cn("hidden h-full w-full flex-col items-center gap-3.5 md:flex")).children(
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
            h.div.class(cn("h-px w-7 bg-border")),
            h.div
              .class(cn("flex min-h-0 flex-col items-center gap-3.5 overflow-y-auto p-1"))
              .children(
                ...recents.map(({ card: recent, chat }) =>
                  Portrait(h, recent, chat, recent === card),
                ),
              ),
            h.div.class(cn("mt-auto flex flex-col items-center gap-2.5")).children(
              RailLink(h, {
                href: AppRoute.print(AppRoute.Settings({ search: { section: "personas" } })),
                label: "Personas",
                active:
                  props.route._tag === "Settings" && props.route.search.section === "personas",
              }).children(Icon(h, UserRound)),
              RailLink(h, {
                href: AppRoute.print(AppRoute.Worlds({ search: {} })),
                label: "Lorebooks",
                active: props.route._tag === "Worlds",
              }).children(Icon(h, BookOpen)),
              RailLink(h, {
                href: AppRoute.print(AppRoute.Settings()),
                label: "Settings",
                active:
                  props.route._tag === "Settings" && props.route.search.section !== "personas",
              }).children(Icon(h, Settings)),
            ),
          ),
        ),
    );
  },
});

export const Rail = RailNoDeps.pipe(
  Component.provide(RecentChats.layer.pipe(Layer.provide(Taverne.layer()))),
);
