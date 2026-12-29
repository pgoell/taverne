import { Command, Component, Head, Query, Router, Subscription, UiSchema } from "@effect/ui";
import { Html, HtmlHead } from "@effect/ui/html";
import { Effect, Layer, Schema, Stream } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Changes } from "./api/Changes.ts";
import { portraitUrl, Taverne } from "./api/Taverne.ts";
import { Rail } from "./components/Rail.ts";
import { cn } from "./components/ui/cn.ts";
import { glass } from "./components/ui/glass.ts";
import { Scene } from "./components/ui/Scene.ts";
import { ToastProvider, ToastStack, toastLayer } from "./components/ui/Toasts.ts";
import { Home } from "./pages/home/Home.ts";
import { RecentChats } from "./queries/chats/RecentChats.ts";
import { ReadMessageLook } from "./queries/settings/media/ReadMessageLook.ts";
import { tagsOf } from "./queries/tags.ts";
import { AppRoute } from "./routes.ts";

const ChatPage = Component.lazy("ChatPage", () =>
  import("./pages/chat/ChatPage.ts").then((module) => module.ChatPage),
);
const AssistantPage = Component.lazy("AssistantPage", () =>
  import("./pages/assistant/AssistantPage.ts").then((module) => module.AssistantPage),
);
const CharacterPage = Component.lazy("CharacterPage", () =>
  import("./pages/characters/CharacterPage.ts").then((module) => module.CharacterPage),
);
const GroupPage = Component.lazy("GroupPage", () =>
  import("./pages/characters/GroupPage.ts").then((module) => module.GroupPage),
);
const SearchPage = Component.lazy("SearchPage", () =>
  import("./pages/search/SearchPage.ts").then((module) => module.SearchPage),
);
const SettingsPage = Component.lazy("SettingsPage", () =>
  import("./pages/settings/SettingsPage.ts").then((module) => module.SettingsPage),
);
const WorldsPage = Component.lazy("WorldsPage", () =>
  import("./pages/worlds/WorldsPage.ts").then((module) => module.WorldsPage),
);

export const AppMessage = UiSchema.TaggedEnum({
  ChangedRoute: { route: AppRoute },
  ClickedHome: {},
  ChangedData: { tags: Schema.Array(Schema.String) },
});

/** Refetches every query under `tags` that is on screen. */
export class RefetchChanged extends Command.Service<RefetchChanged>()("app/RefetchChanged", {
  args: { tags: Schema.Array(Schema.String) },
  invalidates: ({ tags }) => tags.map(Query.Tag),
}) {
  static readonly layer = this.toLayer(() => Effect.void);
}

const changedData = Subscription.make(
  "changes",
  Stream.unwrap(
    Effect.map(Changes, (changes) =>
      changes.stream.pipe(
        Stream.map((change) => tagsOf(change).map((tag) => tag.name)),
        Stream.filter((tags) => tags.length > 0),
        Stream.map((tags) => AppMessage.ChangedData({ tags })),
      ),
    ),
  ),
);

const sceneOf = (route: AppRoute, recent: ReadonlyArray<{ readonly card: string }>) => {
  const card = route._tag === "Chat" ? route.params.card : recent[0]?.card;
  return card === undefined ? undefined : portraitUrl(card);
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
  queries: {
    recent: { query: RecentChats, args: () => ({}) },
    look: { query: ReadMessageLook, args: () => ({}) },
  },
}).make({
  init: ($) => ({ route: $.props.route }),
  update: ($, message) =>
    AppMessage.match(message, {
      ChangedRoute: ({ route }) => ({ route }),
      ClickedHome: () => $.run(Router.push(AppRoute, AppRoute.Home()).pipe(Command.asNoop)),
      ChangedData: ({ tags }) => $.run(RefetchChanged.make({ tags })),
    }),
  subscriptions: ({ model }) => [
    Router.subscription(AppRoute, model.route, (route) => AppMessage.ChangedRoute({ route })),
    changedData,
  ],
  head: () => [Head.titleTemplate((title) => `${title} · Taverne`), HtmlHead.lang("en")],
  view: (h, { route }) =>
    ToastProvider(h, {
      key: "toasts",
      props: {},
      view: () =>
        h.div
          .class(
            cn(
              "relative isolate flex h-full flex-col-reverse gap-2 p-2 *:min-h-0 md:flex-row md:gap-3 md:p-3",
            ),
          )
          .attr(
            "data-message-look",
            AsyncResult.getOrElse(h.queries.look, () => ({ look: "theme" as const })).look,
          )
          .children(
            ToastStack(h, { key: "toasts" }),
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
                  props: {
                    owner: { card: route.params.card },
                    ...(route.search.chat === undefined ? {} : { chat: route.search.chat }),
                    ...(route.search.at === undefined ? {} : { at: route.search.at }),
                  },
                  fallback: (result) =>
                    h.main
                      .class(
                        cn(
                          glass,
                          "flex flex-1 items-center justify-center text-sm text-muted-foreground",
                        ),
                      )
                      .children(result._tag === "Failure" ? "Failed to load chat." : "Loading…"),
                }),
              GroupChat: (route) =>
                ChatPage(h, {
                  key: `${AppRoute.printPath(route)}?${route.search.chat ?? ""}`,
                  props: {
                    owner: { group: route.params.group },
                    ...(route.search.chat === undefined ? {} : { chat: route.search.chat }),
                    ...(route.search.at === undefined ? {} : { at: route.search.at }),
                  },
                  fallback: (result) =>
                    h.main
                      .class(
                        cn(
                          glass,
                          "flex flex-1 items-center justify-center text-sm text-muted-foreground",
                        ),
                      )
                      .children(result._tag === "Failure" ? "Failed to load chat." : "Loading…"),
                }),
              Search: (route) =>
                SearchPage(h, {
                  key: "search",
                  props: { q: route.search.q ?? "" },
                  fallback: (result) =>
                    h.main
                      .class(
                        cn(
                          glass,
                          "flex flex-1 items-center justify-center text-sm text-muted-foreground",
                        ),
                      )
                      .children(result._tag === "Failure" ? "Failed to load search." : "Loading…"),
                }),
              NewCharacter: () =>
                CharacterPage(h, {
                  key: "new",
                  props: { card: null },
                  fallback: (result) =>
                    h.main
                      .class(
                        cn(
                          glass,
                          "flex flex-1 items-center justify-center text-sm text-muted-foreground",
                        ),
                      )
                      .children(result._tag === "Failure" ? "Failed to load editor." : "Loading…"),
                }),
              Character: (route) =>
                CharacterPage(h, {
                  key: route.params.card,
                  props: { card: route.params.card },
                  fallback: (result) =>
                    h.main
                      .class(
                        cn(
                          glass,
                          "flex flex-1 items-center justify-center text-sm text-muted-foreground",
                        ),
                      )
                      .children(
                        result._tag === "Failure" ? "Failed to load character." : "Loading…",
                      ),
                }),
              NewGroup: () =>
                GroupPage(h, {
                  key: "new-group",
                  props: { group: null },
                  fallback: (result) =>
                    h.main
                      .class(
                        cn(
                          glass,
                          "flex flex-1 items-center justify-center text-sm text-muted-foreground",
                        ),
                      )
                      .children(result._tag === "Failure" ? "Failed to load group." : "Loading…"),
                }),
              Group: (route) =>
                GroupPage(h, {
                  key: `group/${route.params.group}`,
                  props: { group: route.params.group },
                  fallback: (result) =>
                    h.main
                      .class(
                        cn(
                          glass,
                          "flex flex-1 items-center justify-center text-sm text-muted-foreground",
                        ),
                      )
                      .children(result._tag === "Failure" ? "Failed to load group." : "Loading…"),
                }),
              Assistant: (route) =>
                AssistantPage(h, {
                  key: `assistant?${route.search.card ?? ""}`,
                  props: { card: route.search.card ?? null },
                  fallback: (result) =>
                    h.main
                      .class(
                        cn(
                          glass,
                          "flex flex-1 items-center justify-center text-sm text-muted-foreground",
                        ),
                      )
                      .children(
                        result._tag === "Failure" ? "Failed to load assistant." : "Loading…",
                      ),
                }),
              Worlds: (route) =>
                WorldsPage(h, {
                  key: `worlds?${route.search.name ?? ""}`,
                  props: { name: route.search.name ?? null },
                  fallback: (result) =>
                    h.main
                      .class(
                        cn(
                          glass,
                          "flex flex-1 items-center justify-center text-sm text-muted-foreground",
                        ),
                      )
                      .children(
                        result._tag === "Failure" ? "Failed to load lorebooks." : "Loading…",
                      ),
                }),
              Settings: (route) =>
                SettingsPage(h, {
                  key: "settings",
                  props: { section: route.search.section ?? "connection" },
                  fallback: (result) =>
                    h.main
                      .class(
                        cn(
                          glass,
                          "flex flex-1 items-center justify-center text-sm text-muted-foreground",
                        ),
                      )
                      .children(
                        result._tag === "Failure" ? "Failed to load settings." : "Loading…",
                      ),
                }),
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
    }),
});

export const App = AppNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      Layer.mergeAll(RecentChats.layer, ReadMessageLook.layer).pipe(Layer.provide(Taverne.layer())),
      RefetchChanged.layer,
      Changes.layer,
      toastLayer,
    ),
  ),
);
