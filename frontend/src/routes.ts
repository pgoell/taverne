import { Route } from "@effect/ui";
import { Schema } from "effect";

/** The parts of the settings page, each its own tab. */
export const SettingsSection = Schema.Literals([
  "connection",
  "generation",
  "prompts",
  "profiles",
  "personas",
  "media",
]);
export type SettingsSection = typeof SettingsSection.Type;

/** Every page of the app. Build each URL with `AppRoute.print`. */
export const AppRoute = Route.union({
  Home: Route.make("/"),
  Chat: Route.make("/chat/:card", {
    params: { card: Schema.String },
    search: { chat: Schema.optional(Schema.String) },
  }),
  Search: Route.make("/search", { search: { q: Schema.optional(Schema.String) } }),
  NewCharacter: Route.make("/characters/new"),
  Character: Route.make("/characters/:card", { params: { card: Schema.String } }),
  Worlds: Route.make("/worlds", { search: { name: Schema.optional(Schema.String) } }),
  Settings: Route.make("/settings", { search: { section: Schema.optional(SettingsSection) } }),
  NotFound: Route.make("/*"),
});
export type AppRoute = typeof AppRoute.Type;

/** The link to one of a character's chats, its newest when `chat` is left out. */
export const chatUrl = (card: string, chat?: string): string =>
  AppRoute.print(AppRoute.Chat({ params: { card }, search: chat === undefined ? {} : { chat } }));
