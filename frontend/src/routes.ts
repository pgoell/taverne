import { Route } from "@effect/ui";
import { Schema } from "effect";

/** Every page of the app. Build each URL with `AppRoute.print`. */
export const AppRoute = Route.union({
  Home: Route.make("/"),
  Chat: Route.make("/chat/:card", { params: { card: Schema.String } }),
  Settings: Route.make("/settings"),
  NotFound: Route.make("/*"),
});
export type AppRoute = typeof AppRoute.Type;

/** The link to a character's newest chat. */
export const chatUrl = (card: string): string =>
  AppRoute.print(AppRoute.Chat({ params: { card } }));
