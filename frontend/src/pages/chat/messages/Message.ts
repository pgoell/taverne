import { Schema } from "effect";
import { stemOf } from "../../../queries/chats/Owner.ts";

/**
 * The part of a SillyTavern chat message the chat view draws. A file holds
 * many more keys; they stay on the server, which writes each message back
 * whole.
 */
export const Message = Schema.Struct({
  name: Schema.String,
  is_user: Schema.optionalKey(Schema.Boolean),
  is_system: Schema.optionalKey(Schema.Boolean),
  mes: Schema.String,
  send_date: Schema.optionalKey(Schema.Json),
  swipes: Schema.optionalKey(Schema.Array(Schema.String)),
  swipe_id: Schema.optionalKey(Schema.Number),
  original_avatar: Schema.optionalKey(Schema.String),
  force_avatar: Schema.optionalKey(Schema.String),
  extra: Schema.optionalKey(
    Schema.Struct({
      reasoning: Schema.optionalKey(Schema.String),
      reasoning_duration: Schema.optionalKey(Schema.NullOr(Schema.Number)),
      display_text: Schema.optionalKey(Schema.String),
      reasoning_display_text: Schema.optionalKey(Schema.String),
      token_count: Schema.optionalKey(Schema.Number),
      model: Schema.optionalKey(Schema.String),
      usage: Schema.optionalKey(
        Schema.Struct({
          prompt: Schema.Number,
          cached: Schema.Number,
          completion: Schema.Number,
          cost: Schema.optionalKey(Schema.NullOr(Schema.Number)),
        }),
      ),
      type: Schema.optionalKey(Schema.String),
      gen_id: Schema.optionalKey(Schema.Json),
      branches: Schema.optionalKey(Schema.Array(Schema.String)),
      bookmark_link: Schema.optionalKey(Schema.String),
      /** The pictures, videos and sounds the message carries. */
      media: Schema.optionalKey(
        Schema.Array(
          Schema.Struct({
            url: Schema.String,
            type: Schema.optionalKey(Schema.String),
            /** The prompt a generated picture was drawn from. */
            title: Schema.optionalKey(Schema.String),
          }),
        ),
      ),
    }),
  ),
});
export type Message = typeof Message.Type;

/**
 * The author's note a chat is read with: its own five `chat_metadata` keys
 * where it has them, and the defaults the settings keep where it does not. The
 * numbers are SillyTavern's own, which the author's note panel names.
 */
export const Note = Schema.Struct({
  prompt: Schema.String,
  interval: Schema.Number,
  position: Schema.Number,
  depth: Schema.Number,
  role: Schema.Number,
});
export type Note = typeof Note.Type;

/** One page of a chat: its messages and the revision a change must name. */
export const ChatPage = Schema.Struct({
  revision: Schema.String,
  total: Schema.Number,
  start: Schema.Number,
  messages: Schema.Array(Message),
  /** The chat's first line, which carries `chat_metadata`. */
  header: Schema.optionalKey(Schema.Json),
  note: Note,
  total_cost: Schema.optionalKey(Schema.NullOr(Schema.Number)),
});
export type ChatPage = typeof ChatPage.Type;

/** The text a message shows: the edited display text when it has one. */
export const shownText = (message: Message): string => message.extra?.display_text ?? message.mes;

/** The thoughts a message shows: the edited display text when it has one. */
export const shownReasoning = (message: Message): string =>
  message.extra?.reasoning_display_text ?? message.extra?.reasoning ?? "";

/** One formatter for every message: building one per call costs more than the rest of a message's view. */
const clock = new Intl.DateTimeFormat([], { hour: "2-digit", minute: "2-digit" });

/** When a message was sent, as a local `21:03`, or empty when the date does not parse. */
export const sentAt = (message: Message): string => {
  const date = message.send_date;
  const time =
    typeof date === "number" ? date : typeof date === "string" ? Date.parse(date) : Number.NaN;
  return Number.isNaN(time) ? "" : clock.format(time);
};

/** The card stem of the character who wrote a message in a group's chat, when it names one. */
export const authorOf = (message: Message): string | undefined =>
  message.original_avatar === undefined || message.original_avatar === ""
    ? undefined
    : stemOf(message.original_avatar);

/** Parent chat name stored in `chat_metadata.main_chat` on branches and checkpoints. */
export const parentChatOf = (header: unknown): string | undefined => {
  if (typeof header !== "object" || header === null) return undefined;
  const metadata = (header as Record<string, unknown>).chat_metadata;
  if (typeof metadata !== "object" || metadata === null) return undefined;
  const main = (metadata as Record<string, unknown>).main_chat;
  return typeof main === "string" && main !== "" ? main : undefined;
};

/** Formats a USD cost cleanly for message metadata and chat totals. */
export const formatCost = (cost: number): string => {
  if (cost <= 0) return "$0.00";
  if (cost < 0.0001) return "<$0.0001";
  if (cost < 0.01) return `$${cost.toFixed(4)}`;
  if (cost < 0.1) return `$${cost.toFixed(3)}`;
  return `$${cost.toFixed(2)}`;
};

const costOf = (message: Message, showCost: boolean): string | undefined => {
  if (!showCost) return undefined;
  const cost = message.extra?.usage?.cost;
  return typeof cost === "number" && Number.isFinite(cost) && cost >= 0
    ? formatCost(cost)
    : undefined;
};

const joined = (parts: ReadonlyArray<string | undefined>): string =>
  parts.filter((part): part is string => part !== undefined).join(" - ");

/** Summary of a message's token, prompt-cache, and cost metadata for its header. */
export const usageBadge = (
  message: Message,
  showCost = false,
):
  | {
      readonly label: string;
      readonly title: string;
      readonly cached: boolean;
      readonly cacheLabel?: string;
      readonly costLabel?: string;
    }
  | undefined => {
  const usage = message.extra?.usage;
  const costLabel = costOf(message, showCost);
  const tokens = message.extra?.token_count ?? usage?.completion;
  if (tokens === undefined && costLabel === undefined) return undefined;
  const model = message.extra?.model;
  const costExtra = costLabel === undefined ? {} : { costLabel };
  if (usage === undefined || usage.prompt <= 0) {
    const tokenNote =
      tokens === undefined
        ? undefined
        : model === undefined
          ? `${tokens} completion tokens`
          : `${tokens} tokens`;
    return {
      label: tokens !== undefined ? `${tokens}t` : (costLabel ?? ""),
      title: joined([tokenNote, costLabel, model]),
      cached: false,
      ...costExtra,
    };
  }
  const pct = Math.min(100, Math.round((usage.cached / usage.prompt) * 100));
  return {
    label: usage.cached > 0 ? `${tokens}t - ${pct}% cached` : `${tokens}t`,
    title: joined([
      `${usage.prompt.toLocaleString()} prompt (${usage.cached.toLocaleString()} cached, ${pct}%)`,
      `${usage.completion.toLocaleString()} completion`,
      costLabel,
      model,
    ]),
    cached: usage.cached > 0,
    cacheLabel: `${pct}% cached`,
    ...costExtra,
  };
};
