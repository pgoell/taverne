import { Command, Component, Head, Router, UiSchema } from "@effect/ui";
import { Html, HtmlHead } from "@effect/ui/html";
import { Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { pictureUrl, Taverne } from "./api/Taverne.ts";
import { Rail } from "./components/Rail.ts";
import { cn } from "./components/ui/cn.ts";
import { glass } from "./components/ui/glass.ts";
import { Scene } from "./components/ui/Scene.ts";
import { CharacterPage } from "./pages/characters/CharacterPage.ts";
import { ChatPage } from "./pages/chat/ChatPage.ts";
import { Home } from "./pages/Home.ts";
import { SearchPage } from "./pages/Search.ts";
import { SettingsPage } from "./pages/settings/SettingsPage.ts";
import { WorldsPage } from "./pages/worlds/WorldsPage.ts";
import { RecentChats } from "./queries/chats/RecentChats.ts";
import { AppRoute } from "./routes.ts";

export const AppMessage = UiSchema.TaggedEnum({
  ChangedRoute: { route: AppRoute },
  ClickedHome: {},
});

const sceneOf = (route: AppRoute, recent: ReadonlyArray<{ readonly card: string }>) => {
  const card = route._tag === "Chat" ? route.params.card : recent[0]?.card;
  return card === undefined ? undefined : pictureUrl(card);
};

/**
 * The window: the scene behind everything, the rail at the left edge and the
 * page the route names beside it.
 */
export const AppNoDeps = Html.component({
  name: "App",
  props: Schema.Struct({ route: AppRoute }),
  model: Schema.Struct({ route: AppRoute }),
  message: AppMessage,
  queries: { recent: { query: RecentChats, args: () => ({}) } },
}).make({
  init: ($) => ({ route: $.props.route }),
  update: ($, message) =>
    AppMessage.match(message, {
      ChangedRoute: ({ route }) => ({ route }),
      ClickedHome: () => $.run(Router.push(AppRoute, AppRoute.Home()).pipe(Command.asNoop)),
    }),
  subscriptions: ({ model }) => [
    Router.subscription(AppRoute, model.route, (route) => AppMessage.ChangedRoute({ route })),
  ],
  head: () => [Head.titleTemplate((title) => `${title} · Taverne`), HtmlHead.lang("en")],
  view: (h, { route }) =>
    h.div
      .class(
        cn(
          "relative isolate flex h-full flex-col-reverse gap-2 p-2 *:min-h-0 md:flex-row md:gap-3 md:p-3",
        ),
      )
      .children(
        Scene(
          h,
          sceneOf(
            route,
            AsyncResult.getOrElse(h.queries.recent, () => []),
          ),
        ),
        Rail(h, { props: { route } }),
        AppRoute.match(route, {
          Home: (route) => Home(h, { key: AppRoute.printPath(route) }),
          Chat: (route) =>
            ChatPage(h, {
              key: `${AppRoute.printPath(route)}?${route.search.chat ?? ""}`,
              props:
                route.search.chat === undefined
                  ? { card: route.params.card }
                  : { card: route.params.card, chat: route.search.chat },
            }),
          Search: (route) => SearchPage(h, { key: "search", props: { q: route.search.q ?? "" } }),
          NewCharacter: () => CharacterPage(h, { key: "new", props: { card: null } }),
          Character: (route) =>
            CharacterPage(h, { key: route.params.card, props: { card: route.params.card } }),
          Worlds: (route) =>
            WorldsPage(h, {
              key: `worlds?${route.search.name ?? ""}`,
              props: { name: route.search.name ?? null },
            }),
          Settings: (route) => SettingsPage(h, route.search.section ?? "connection"),
          NotFound: () =>
            h.main
              .class(cn(glass, "flex flex-1 flex-col items-center justify-center gap-4"))
              .children(
                h.h1.class(cn("font-serif text-3xl")).children("Nothing here"),
                h.button
                  .class(
                    cn(
                      "rounded-md bg-primary px-4 py-2 text-sm font-semibold text-primary-foreground",
                    ),
                  )
                  .attr("type", "button")
                  .on("click", AppMessage.ClickedHome())
                  .children("Back home"),
              ),
        }),
      ),
});

export const App = AppNoDeps.pipe(
  Component.provide(RecentChats.layer.pipe(Layer.provide(Taverne.layer()))),
);
