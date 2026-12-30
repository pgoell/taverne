import { Route } from "@effect/ui";
import { Schema } from "effect";
import { byOwner, type Owner } from "./queries/chats/Owner.ts";

/** The parts of the settings page, each its own tab. */
export const SettingsSection = Schema.Literals([
  "connection",
  "generation",
  "prompts",
  "worlds",
  "profiles",
  "personas",
  "speech",
  "translate",
  "quick-replies",
  "media",
  "caption",
  "expressions",
  "images",
  "vectors",
  "backup",
]);
export type SettingsSection = typeof SettingsSection.Type;

/** Every page of the app. Build each URL with `AppRoute.print`. */
export const AppRoute = Route.union({
  Home: Route.make("/"),
  Discover: Route.make("/discover"),
  Chat: Route.make("/chat/:card", {
    params: { card: Schema.String },
    search: {
      chat: Schema.optional(Schema.String),
      at: Schema.optional(Schema.Int.check(Schema.isGreaterThanOrEqualTo(0))),
    },
  }),
  GroupChat: Route.make("/group/:group", {
    params: { group: Schema.String },
    search: {
      chat: Schema.optional(Schema.String),
      at: Schema.optional(Schema.Int.check(Schema.isGreaterThanOrEqualTo(0))),
    },
  }),
  Search: Route.make("/search", { search: { q: Schema.optional(Schema.String) } }),
  NewCharacter: Route.make("/characters/new"),
  Character: Route.make("/characters/:card", { params: { card: Schema.String } }),
  NewGroup: Route.make("/groups/new"),
  Group: Route.make("/groups/:group", { params: { group: Schema.String } }),
  Assistant: Route.make("/assistant", {
    search: {
      card: Schema.optional(Schema.String),
      group: Schema.optional(Schema.String),
      chat: Schema.optional(Schema.String),
      world: Schema.optional(Schema.String),
    },
  }),
  Worlds: Route.make("/worlds", { search: { name: Schema.optional(Schema.String) } }),
  Settings: Route.make("/settings", {
    search: {
      section: Schema.optional(SettingsSection),
      code: Schema.optional(Schema.String),
      state: Schema.optional(Schema.String),
      error: Schema.optional(Schema.String),
      error_description: Schema.optional(Schema.String),
    },
  }),
  NotFound: Route.make("/*"),
});
export type AppRoute = typeof AppRoute.Type;

const chatSearch = (chat: string | undefined, at: number | undefined) => ({
  ...(chat === undefined ? {} : { chat }),
  ...(at === undefined ? {} : { at }),
});

/**
 * The link to one of a character's chats, its newest when `chat` is left out,
 * opened on message `at` rather than at the end when it names one.
 */
export const chatUrl = (card: string, chat?: string, at?: number): string =>
  AppRoute.print(AppRoute.Chat({ params: { card }, search: chatSearch(chat, at) }));

/**
 * The link to one of a group's chats, its newest when `chat` is left out,
 * opened on message `at` when it names one.
 */
export const groupChatUrl = (group: string, chat?: string, at?: number): string =>
  AppRoute.print(AppRoute.GroupChat({ params: { group }, search: chatSearch(chat, at) }));

/** The route of one chat of a character or a group. */
export const chatRoute = (owner: Owner, chat: string, at?: number): AppRoute =>
  byOwner<AppRoute>(owner, {
    card: (card) => AppRoute.Chat({ params: { card }, search: chatSearch(chat, at) }),
    group: (group) => AppRoute.GroupChat({ params: { group }, search: chatSearch(chat, at) }),
  });

/** The link to the assistant, optionally pre-scoped to a character, group, chat, or lorebook. */
export const assistantUrl = (
  card?: string,
  options?: {
    readonly group?: string | undefined;
    readonly chat?: string | undefined;
    readonly world?: string | undefined;
  },
): string =>
  AppRoute.print(
    AppRoute.Assistant({
      search: {
        ...(card === undefined ? {} : { card }),
        ...(options?.group === undefined ? {} : { group: options.group }),
        ...(options?.chat === undefined ? {} : { chat: options.chat }),
        ...(options?.world === undefined ? {} : { world: options.world }),
      },
    }),
  );
