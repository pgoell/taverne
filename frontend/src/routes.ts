import { Route } from "@effect/ui";
import { Schema } from "effect";
import { byOwner, type Owner } from "./queries/chats/Owner.ts";

/** The parts of the settings page, each its own tab. */
export const SettingsSection = Schema.Literals([
  "connection",
  "generation",
  "prompts",
  "profiles",
  "personas",
  "speech",
  "quick-replies",
]);
export type SettingsSection = typeof SettingsSection.Type;

/** Every page of the app. Build each URL with `AppRoute.print`. */
export const AppRoute = Route.union({
  Home: Route.make("/"),
  Chat: Route.make("/chat/:card", {
    params: { card: Schema.String },
    search: { chat: Schema.optional(Schema.String) },
  }),
  GroupChat: Route.make("/group/:group", {
    params: { group: Schema.String },
    search: { chat: Schema.optional(Schema.String) },
  }),
  Search: Route.make("/search", { search: { q: Schema.optional(Schema.String) } }),
  NewCharacter: Route.make("/characters/new"),
  Character: Route.make("/characters/:card", { params: { card: Schema.String } }),
  NewGroup: Route.make("/groups/new"),
  Group: Route.make("/groups/:group", { params: { group: Schema.String } }),
  Worlds: Route.make("/worlds", { search: { name: Schema.optional(Schema.String) } }),
  Settings: Route.make("/settings", { search: { section: Schema.optional(SettingsSection) } }),
  NotFound: Route.make("/*"),
});
export type AppRoute = typeof AppRoute.Type;

/** The link to one of a character's chats, its newest when `chat` is left out. */
export const chatUrl = (card: string, chat?: string): string =>
  AppRoute.print(AppRoute.Chat({ params: { card }, search: chat === undefined ? {} : { chat } }));

/** The link to one of a group's chats, its newest when `chat` is left out. */
export const groupChatUrl = (group: string, chat?: string): string =>
  AppRoute.print(
    AppRoute.GroupChat({ params: { group }, search: chat === undefined ? {} : { chat } }),
  );

/** The route of one chat of a character or a group. */
export const chatRoute = (owner: Owner, chat: string): AppRoute =>
  byOwner<AppRoute>(owner, {
    card: (card) => AppRoute.Chat({ params: { card }, search: { chat } }),
    group: (group) => AppRoute.GroupChat({ params: { group }, search: { chat } }),
  });
