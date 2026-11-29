import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Groups_Mode, Groups_Strategy } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { ChatsTag } from "../tags.ts";

/**
 * SillyTavern's group file numbers `activation_strategy` and
 * `generation_mode` by their place in these lists
 * (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/group-chats.js>).
 */
const strategies: ReadonlyArray<Groups_Strategy> = ["natural", "list", "manual", "pooled"];
const modes: ReadonlyArray<Groups_Mode> = ["swap", "append", "append_disabled"];

/** A group as the app shows and edits it, and the whole file it was read from. */
export const Group = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  members: Schema.Array(Schema.String),
  muted: Schema.Array(Schema.String),
  strategy: Groups_Strategy,
  mode: Groups_Mode,
  selfResponses: Schema.Boolean,
  autoDelay: Schema.Number,
  fav: Schema.Boolean,
  chat: Schema.String,
  lastChat: Schema.NullOr(Schema.Number),
  fields: Schema.Record(Schema.String, Schema.Json),
});
export type Group = typeof Group.Type;

const strings = (value: unknown): ReadonlyArray<string> =>
  Array.isArray(value) ? value.filter((item) => typeof item === "string") : [];

const numberOr = (value: unknown, fallback: number): number =>
  typeof value === "number" && Number.isFinite(value) ? value : fallback;

/** Reads a group's file, every key it holds kept in `fields` to write back. */
export const groupOf = (fields: { readonly [key: string]: Schema.Json }): Group => ({
  id: String(fields.id ?? ""),
  name: typeof fields.name === "string" ? fields.name : "Group",
  members: strings(fields.members),
  muted: strings(fields.disabled_members),
  strategy: strategies[numberOr(fields.activation_strategy, 0)] ?? "natural",
  mode: modes[numberOr(fields.generation_mode, 0)] ?? "swap",
  selfResponses: fields.allow_self_responses === true,
  autoDelay: numberOr(fields.auto_mode_delay, 5),
  fav: fields.fav === true || fields.fav === "true",
  chat: typeof fields.chat_id === "string" ? fields.chat_id : "",
  lastChat: typeof fields.date_last_chat === "number" ? fields.date_last_chat : null,
  fields,
});

/** The file of `group` with what the app edits written into it, every other key as it was. */
export const fieldsOf = (group: Group): { readonly [key: string]: Schema.Json } => ({
  ...group.fields,
  name: group.name,
  members: [...group.members],
  disabled_members: [...group.muted],
  activation_strategy: strategies.indexOf(group.strategy),
  generation_mode: modes.indexOf(group.mode),
  allow_self_responses: group.selfResponses,
  auto_mode_delay: group.autoDelay,
  fav: group.fav,
});

/** Every group, the one chatted in last first. */
export class ListGroups extends Query.Service<ListGroups>()("queries/ListGroups", {
  success: Schema.Array(Group),
  error: Schema.String,
  staleTime: "10 seconds",
  tags: [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () =>
        taverne.listGroups(undefined).pipe(
          Effect.map((groups) =>
            groups.map(groupOf).sort((a, b) => (b.lastChat ?? 0) - (a.lastChat ?? 0)),
          ),
          withReason,
        );
    }),
  );
}
