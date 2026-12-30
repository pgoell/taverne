import { Command, Component, Head, Query, Router, Subscription, UiSchema } from "@effect/ui";
import { Html, HtmlHead, HtmlSubscription } from "@effect/ui/html";
import { Effect, Layer, Schema, Stream } from "effect";
import { AsyncResult } from "effect/reactivity";
import { LogIn } from "lucide";
import { Changes } from "./api/Changes.ts";
import { authExpired, portraitUrl, Taverne } from "./api/Taverne.ts";
import {
  bootstrapFeedbackMode,
  loadFeedbackSettings,
  saveFeedbackSettings,
} from "./components/feedback/inspect.ts";
import { Rail } from "./components/Rail.ts";
import { cn } from "./components/ui/cn.ts";
import { glass } from "./components/ui/glass.ts";
import { Icon } from "./components/ui/Icon.ts";
import { Scene } from "./components/ui/Scene.ts";
import { ToastProvider, ToastStack, toastLayer } from "./components/ui/Toasts.ts";
import { Home } from "./pages/home/Home.ts";
import { oauthCallbackOf } from "./pages/settings/profiles/openRouterOAuth.ts";
import { RecentChats } from "./queries/chats/RecentChats.ts";
import { ReadMessageLook } from "./queries/settings/media/ReadMessageLook.ts";
import { tagsOf } from "./queries/tags.ts";
import { AppRoute } from "./routes.ts";

const DiscoverPage = Component.lazy("DiscoverPage", () =>
  import("./pages/home/discover/DiscoverPage.ts").then((module) => module.DiscoverPage),
);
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
const FeedbackOverlay = Component.lazy("FeedbackOverlay", () =>
  import("./components/feedback/FeedbackOverlay.ts").then((module) => module.FeedbackOverlay),
);

export const AppMessage = UiSchema.TaggedEnum({
  ChangedRoute: { route: AppRoute },
  ClickedHome: {},
  ChangedData: { tags: Schema.Array(Schema.String) },
  ChangedSession: { expired: Schema.Boolean },
  ClickedSignIn: {},
  PressedFeedbackShortcut: {},
  RequestedHideFeedback: {},
});

/** Refetches every query under `tags` that is on screen. */
export class RefetchChanged extends Command.Service<RefetchChanged>()("app/RefetchChanged", {
  args: { tags: Schema.Array(Schema.String) },
  invalidates: ({ tags }) => tags.map(Query.Tag),
}) {
  static readonly layer = this.toLayer(() => Effect.void);
}

/** Persists the user's opt-in to show the click-to-feedback overlay. */
export class PersistFeedbackOptIn extends Command.Service<PersistFeedbackOptIn>()(
  "app/PersistFeedbackOptIn",
  {},
) {
  static readonly layer = this.toLayer(() =>
    Effect.sync(() => {
      const current = loadFeedbackSettings();
      saveFeedbackSettings({ ...current, enabled: true });
    }),
  );
}

/** Reloads the document so a reverse-proxy auth gate can refresh the session. */
export class ReloadPage extends Command.Service<ReloadPage>()("app/ReloadPage", {}) {
  static readonly layer = this.toLayer(() =>
    Effect.sync(() => {
      window.location.reload();
    }),
  );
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

const sessionStatus = Subscription.make(
  "session",
  authExpired.pipe(Stream.map((expired) => AppMessage.ChangedSession({ expired }))),
);

const sceneOf = (route: AppRoute, recent: ReadonlyArray<{ readonly card: string }>) => {
  const card = route._tag === "Chat" ? route.params.card : recent[0]?.card;
  return card === undefined ? undefined : portraitUrl(card);
};

const pageFallback =
  <M>(h: Html.H<M>, label: string) =>
  (result: { readonly _tag: string }) =>
    h.main
      .class(cn(glass, "flex flex-1 items-center justify-center text-sm text-muted-foreground"))
      .children(result._tag === "Failure" ? `Failed to load ${label}.` : "Loading…");

const SessionBanner = <M>(h: Html.H<M>, onSignIn: M) =>
  h.div
    .class(
      cn(
        "fixed inset-x-3 top-3 z-40 mx-auto flex max-w-xl flex-wrap items-center gap-3 rounded-xl border border-primary/40 bg-popover px-4 py-3 text-sm shadow-2xl shadow-black/60 backdrop-blur-md",
      ),
    )
    .attr("role", "alert")
    .children(
      Icon(h, LogIn, "size-4 shrink-0 text-primary"),
      h.div
        .class(cn("min-w-0 flex-1"))
        .children(
          h.p.class(cn("font-semibold")).children("Your session expired"),
          h.p
            .class(cn("text-xs text-muted-foreground"))
            .children("Sign in again to reconnect. Anything already on screen stays visible."),
        ),
      h.button
        .class(
          cn(
            "inline-flex h-8 shrink-0 items-center gap-1.5 rounded-md bg-primary px-3 text-xs font-semibold text-primary-foreground transition-colors hover:bg-primary/90",
          ),
        )
        .attr("type", "button")
        .on("click", onSignIn)
        .children("Sign in"),
    );

/**
 * The window: the scene behind everything, the rail at the left edge and the
 * page the route names beside it.
 */
export const AppNoDeps = Html.component({
  name: "App",
  props: Schema.Struct({ route: AppRoute }),
  model: Schema.Struct({
    route: AppRoute,
    sessionExpired: Schema.Boolean,
    feedbackEnabled: Schema.Boolean,
  }),
  message: AppMessage,
  queries: {
    recent: { query: RecentChats, args: () => ({}) },
    look: { query: ReadMessageLook, args: () => ({}) },
  },
}).make({
  init: ($) => ({
    route: $.props.route,
    sessionExpired: false,
    feedbackEnabled: bootstrapFeedbackMode(),
  }),
  update: ($, message) =>
    AppMessage.match(message, {
      ChangedRoute: ({ route }) => $.evolve({ route }),
      ClickedHome: () => $.run(Router.push(AppRoute, AppRoute.Home()).pipe(Command.asNoop)),
      ChangedData: ({ tags }) => $.run(RefetchChanged.make({ tags })),
      ChangedSession: ({ expired }) => $.evolve({ sessionExpired: expired }),
      ClickedSignIn: () => $.run(ReloadPage.make({})),
      PressedFeedbackShortcut: () =>
        $.evolve({ feedbackEnabled: true }).run(PersistFeedbackOptIn.make({})),
      RequestedHideFeedback: () => $.evolve({ feedbackEnabled: false }),
    }),
  subscriptions: ({ model }) => [
    Router.subscription(AppRoute, model.route, (route) => AppMessage.ChangedRoute({ route })),
    changedData,
    sessionStatus,
    !model.feedbackEnabled &&
      HtmlSubscription.onDocument("keydown", ({ key, alt, shift, ctrl, meta, defaultPrevented }) =>
        !defaultPrevented && alt && shift && !ctrl && !meta && key.toLowerCase() === "f"
          ? AppMessage.PressedFeedbackShortcut()
          : undefined,
      ),
  ],
  head: () => [Head.titleTemplate((title) => `${title} · Taverne`), HtmlHead.lang("en")],
  view: (h, { route, sessionExpired, feedbackEnabled }) => {
    const inChat = route._tag === "Chat" || route._tag === "GroupChat";
    const look = AsyncResult.getOrElse(h.queries.look, () => ({
      look: "theme" as const,
      show_thinking: true,
      show_internal_states: true,
    }));
    return ToastProvider(h, {
      key: "toasts",
      props: {},
      view: () =>
        h.div
          .class(
            cn(
              "relative isolate flex h-full flex-col-reverse *:min-h-0 md:flex-row md:gap-3 md:p-3",
              inChat ? "gap-0 p-0" : "gap-2 p-2",
            ),
          )
          .attr("data-message-look", look.look)
          .attr("data-internal-states", look.show_internal_states ? "shown" : "hidden")
          .children(
            sessionExpired && SessionBanner(h, AppMessage.ClickedSignIn()),
            ToastStack(h, { key: "toasts" }),
            feedbackEnabled &&
              FeedbackOverlay(h, {
                key: "dev-feedback",
                props: { allowHide: !import.meta.env.DEV },
                onEmit: { RequestedHide: () => AppMessage.RequestedHideFeedback() },
              }),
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
              Discover: () =>
                DiscoverPage(h, {
                  key: "discover",
                  fallback: pageFallback(h, "discover"),
                }),
              Chat: (route) =>
                ChatPage(h, {
                  key: `${AppRoute.printPath(route)}?${route.search.chat ?? ""}`,
                  props: {
                    owner: { card: route.params.card },
                    ...(route.search.chat === undefined ? {} : { chat: route.search.chat }),
                    ...(route.search.at === undefined ? {} : { at: route.search.at }),
                  },
                  fallback: pageFallback(h, "chat"),
                }),
              GroupChat: (route) =>
                ChatPage(h, {
                  key: `${AppRoute.printPath(route)}?${route.search.chat ?? ""}`,
                  props: {
                    owner: { group: route.params.group },
                    ...(route.search.chat === undefined ? {} : { chat: route.search.chat }),
                    ...(route.search.at === undefined ? {} : { at: route.search.at }),
                  },
                  fallback: pageFallback(h, "chat"),
                }),
              Search: (route) =>
                SearchPage(h, {
                  key: "search",
                  props: { q: route.search.q ?? "" },
                  fallback: pageFallback(h, "search"),
                }),
              NewCharacter: () =>
                CharacterPage(h, {
                  key: "new",
                  props: { card: null },
                  fallback: pageFallback(h, "editor"),
                }),
              Character: (route) =>
                CharacterPage(h, {
                  key: route.params.card,
                  props: { card: route.params.card },
                  fallback: pageFallback(h, "character"),
                }),
              NewGroup: () =>
                GroupPage(h, {
                  key: "new-group",
                  props: { group: null },
                  fallback: pageFallback(h, "group"),
                }),
              Group: (route) =>
                GroupPage(h, {
                  key: `group/${route.params.group}`,
                  props: { group: route.params.group },
                  fallback: pageFallback(h, "group"),
                }),
              Assistant: (route) =>
                AssistantPage(h, {
                  key: `assistant?${route.search.card ?? ""}&${route.search.group ?? ""}&${route.search.chat ?? ""}&${route.search.world ?? ""}`,
                  props: {
                    card: route.search.card ?? null,
                    group: route.search.group ?? null,
                    chat: route.search.chat ?? null,
                    world: route.search.world ?? null,
                  },
                  fallback: pageFallback(h, "assistant"),
                }),
              Worlds: (route) =>
                WorldsPage(h, {
                  key: `worlds?${route.search.name ?? ""}`,
                  props: { name: route.search.name ?? null },
                  fallback: pageFallback(h, "lorebooks"),
                }),
              Settings: (route) =>
                SettingsPage(h, {
                  key: "settings",
                  props: {
                    section: route.search.section ?? "connection",
                    oauth: oauthCallbackOf(route.search),
                  },
                  fallback: pageFallback(h, "settings"),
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
    });
  },
});

export const App = AppNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      Layer.mergeAll(RecentChats.layer, ReadMessageLook.layer).pipe(Layer.provide(Taverne.layer())),
      RefetchChanged.layer,
      PersistFeedbackOptIn.layer,
      ReloadPage.layer,
      Changes.layer,
      toastLayer,
    ),
  ),
);
