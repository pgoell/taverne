import type { Query } from "@effect/ui";
import { Option, Schema } from "effect";
import type { Assistant_Target } from "../../api/generated.ts";
import { CharactersTag, QuickRepliesTag, SettingsTag, WorldsTag } from "../../queries/tags.ts";
import { AppRoute } from "../../routes.ts";

/** What a proposal changes, one variant per area of the app; a new thing leaves its id out. */
export const Target = Schema.Union([
  Schema.Struct({ area: Schema.Literal("character"), card: Schema.optionalKey(Schema.String) }),
  Schema.Struct({
    area: Schema.Literal("lorebook_entry"),
    lorebook: Schema.String,
    uid: Schema.optionalKey(Schema.Number),
  }),
  Schema.Struct({
    area: Schema.Literal("prompt"),
    preset: Schema.String,
    identifier: Schema.optionalKey(Schema.String),
  }),
  Schema.Struct({ area: Schema.Literal("preset"), preset: Schema.String }),
  Schema.Struct({ area: Schema.Literal("regex"), id: Schema.optionalKey(Schema.String) }),
  Schema.Struct({
    area: Schema.Literal("quick_reply"),
    set: Schema.String,
    id: Schema.optionalKey(Schema.Number),
  }),
  Schema.Struct({ area: Schema.Literal("persona"), avatar: Schema.String }),
]);
export type Target = typeof Target.Type;

const decodeTarget = Schema.decodeUnknownOption(Target);

/** The target the server sent, with the ids it left null dropped; `undefined` for one this app does not know. */
export const targetOf = (sent: Assistant_Target): Target | undefined =>
  Option.getOrUndefined(
    decodeTarget(Object.fromEntries(Object.entries(sent).filter(([, value]) => value !== null))),
  );

/** Whether applying the proposal makes something new rather than changing what is there. */
export const isNew = (target: Target): boolean => {
  switch (target.area) {
    case "character":
      return target.card === undefined;
    case "lorebook_entry":
      return target.uid === undefined;
    case "prompt":
      return target.identifier === undefined;
    case "regex":
    case "quick_reply":
      return target.id === undefined;
    case "preset":
    case "persona":
      return false;
  }
};

/** The field a new thing cannot be made without, which the user cannot leave out. */
export const neededOf = (target: Target): string | undefined =>
  target.area === "character" && target.card === undefined ? "name" : undefined;

const nouns: Readonly<Record<Target["area"], string>> = {
  character: "character",
  lorebook_entry: "lorebook entry",
  prompt: "prompt",
  preset: "preset",
  regex: "regex script",
  quick_reply: "quick reply",
  persona: "persona",
};

export const nounOf = (target: Target): string => nouns[target.area];

/** The heading of a proposal card. */
export const headingOf = (target: Target, title: string): string =>
  isNew(target)
    ? `New ${nounOf(target)}${title === "" ? "" : `: ${title}`}`
    : target.area === "preset"
      ? `Samplers of ${title}`
      : `Changes to ${title}`;

/** Where the user sees what applying wrote, `written` being what the server answered. */
export const placeOf = (
  target: Target,
  title: string,
  written: string,
): { readonly href: string; readonly label: string } | undefined => {
  const settings = (section: "prompts" | "quick-replies" | "personas", label: string) => ({
    href: AppRoute.print(AppRoute.Settings({ search: { section } })),
    label,
  });
  switch (target.area) {
    case "character":
      return {
        href: AppRoute.print(AppRoute.Character({ params: { card: written } })),
        label: `Open ${title || written}`,
      };
    case "lorebook_entry":
      return {
        href: AppRoute.print(AppRoute.Worlds({ search: { name: target.lorebook } })),
        label: `Open ${target.lorebook}`,
      };
    case "prompt":
    case "preset":
      return settings("prompts", "Open prompts");
    case "quick_reply":
      return settings("quick-replies", "Open quick replies");
    case "persona":
      return settings("personas", "Open personas");
    case "regex":
      return undefined;
  }
};

/** The queries applying a change to `target` makes stale. */
export const tagsOf = (target: Target): ReadonlyArray<Query.Tag> => {
  switch (target.area) {
    case "character":
      return [CharactersTag];
    case "lorebook_entry":
      return [WorldsTag];
    case "quick_reply":
      return [QuickRepliesTag];
    case "prompt":
    case "preset":
    case "regex":
    case "persona":
      return [SettingsTag];
  }
};
