import { Route } from "@effect/ui";
import { Schema } from "effect";

/** Every page of the app. Build each URL with `AppRoute.print`. */
export const AppRoute = Route.union({
  Home: Route.make("/"),
  Chat: Route.make("/chat/:card", {
    params: { card: Schema.String },
    search: { chat: Schema.optional(Schema.String) },
  }),
  Settings: Route.make("/settings"),
  NotFound: Route.make("/*"),
});
export type AppRoute = typeof AppRoute.Type;

/** The link to one of a character's chats, its newest when `chat` is left out. */
export const chatUrl = (card: string, chat?: string): string =>
  AppRoute.print(AppRoute.Chat({ params: { card }, search: chat === undefined ? {} : { chat } }));
