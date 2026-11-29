import { Schema } from "effect";

/**
 * The version of a set file SillyTavern 1.19.0 reads as it stands. A payload
 * carrying any other version is read as a pre-rewrite file, whose replies live
 * under `quickReplySlots`, so a save that leaves it out loses every reply
 * (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/QuickReplySet.js#L362>).
 */
export const VERSION = 2;

/** The colour `QuickReplySet` starts a set off with. */
export const TRANSPARENT = "transparent";

type Fields = { readonly [key: string]: Schema.Json };

/**
 * One entry of a quick reply's context menu: another set to offer under the
 * reply, and whether its reply is sent after this one rather than on its own,
 * the shape of `QuickReplyContextLink`.
 */
export const ContextLink = Schema.Struct({
  set: Schema.String,
  isChained: Schema.Boolean,
  kept: Schema.Record(Schema.String, Schema.Json),
});
export type ContextLink = typeof ContextLink.Type;

/**
 * One quick reply: the button, the STscript it runs, and when it runs without
 * being pressed, the shape of `QuickReply`. `kept` holds the entry as the file
 * carried it, so a save puts back every key this editor does not know.
 */
export const Reply = Schema.Struct({
  id: Schema.NullOr(Schema.Number),
  icon: Schema.NullOr(Schema.String),
  showLabel: Schema.Boolean,
  label: Schema.String,
  title: Schema.String,
  message: Schema.String,
  contextList: Schema.Array(ContextLink),
  preventAutoExecute: Schema.Boolean,
  isHidden: Schema.Boolean,
  executeOnStartup: Schema.Boolean,
  executeOnUser: Schema.Boolean,
  executeOnAi: Schema.Boolean,
  executeOnChatChange: Schema.Boolean,
  executeOnGroupMemberDraft: Schema.Boolean,
  executeOnNewChat: Schema.Boolean,
  executeBeforeGeneration: Schema.Boolean,
  automationId: Schema.String,
  kept: Schema.Record(Schema.String, Schema.Json),
});
export type Reply = typeof Reply.Type;

/** A set of quick replies, the shape of one `QuickReplies/<name>.json`. */
export const QuickReplySet = Schema.Struct({
  name: Schema.String,
  disableSend: Schema.Boolean,
  placeBeforeInput: Schema.Boolean,
  injectInput: Schema.Boolean,
  color: Schema.String,
  onlyBorderColor: Schema.Boolean,
  replies: Schema.Array(Reply),
  idIndex: Schema.Number,
  kept: Schema.Record(Schema.String, Schema.Json),
});
export type QuickReplySet = typeof QuickReplySet.Type;

const object = (value: unknown): Fields =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Fields) : {};

const objects = (value: unknown): ReadonlyArray<Fields> =>
  Array.isArray(value) ? value.map((entry: unknown) => object(entry)) : [];

const text = (fields: Fields, key: string): string => {
  const value = fields[key];
  return typeof value === "string" ? value : "";
};

const flag = (fields: Fields, key: string, missing: boolean): boolean => {
  const value = fields[key];
  return typeof value === "boolean" ? value : missing;
};

const count = (fields: Fields, key: string, missing: number): number => {
  const value = fields[key];
  return typeof value === "number" ? value : missing;
};

const maybe = (fields: Fields, key: string): string | null => {
  const value = fields[key];
  return typeof value === "string" ? value : null;
};

/** What a `new QuickReply()` holds: every flag off but `preventAutoExecute`. */
export const freshReply: Reply = {
  id: null,
  icon: null,
  showLabel: false,
  label: "",
  title: "",
  message: "",
  contextList: [],
  preventAutoExecute: true,
  isHidden: false,
  executeOnStartup: false,
  executeOnUser: false,
  executeOnAi: false,
  executeOnChatChange: false,
  executeOnGroupMemberDraft: false,
  executeOnNewChat: false,
  executeBeforeGeneration: false,
  automationId: "",
  kept: {},
};

const linkOf = (fields: Fields): ContextLink => ({
  set: text(fields, "set"),
  isChained: flag(fields, "isChained", false),
  kept: fields,
});

const replyOf = (fields: Fields): Reply => ({
  id: typeof fields.id === "number" ? fields.id : null,
  icon: maybe(fields, "icon"),
  showLabel: flag(fields, "showLabel", freshReply.showLabel),
  label: text(fields, "label"),
  title: text(fields, "title"),
  message: text(fields, "message"),
  contextList: objects(fields.contextList).map(linkOf),
  preventAutoExecute: flag(fields, "preventAutoExecute", freshReply.preventAutoExecute),
  isHidden: flag(fields, "isHidden", freshReply.isHidden),
  executeOnStartup: flag(fields, "executeOnStartup", false),
  executeOnUser: flag(fields, "executeOnUser", false),
  executeOnAi: flag(fields, "executeOnAi", false),
  executeOnChatChange: flag(fields, "executeOnChatChange", false),
  executeOnGroupMemberDraft: flag(fields, "executeOnGroupMemberDraft", false),
  executeOnNewChat: flag(fields, "executeOnNewChat", false),
  executeBeforeGeneration: flag(fields, "executeBeforeGeneration", false),
  automationId: text(fields, "automationId"),
  kept: fields,
});

/** An empty set under `name`, holding what a `new QuickReplySet()` holds. */
export const freshSet = (name: string): QuickReplySet => ({
  name,
  disableSend: false,
  placeBeforeInput: false,
  injectInput: false,
  color: TRANSPARENT,
  onlyBorderColor: false,
  replies: [],
  idIndex: 0,
  kept: {},
});

/**
 * Reads a set file. The server migrates a pre-rewrite file before it answers,
 * so every answer carries `qrList`; a key it lacks reads as the default
 * SillyTavern's `QuickReplySet.from` leaves it at.
 */
export const setOf = (fields: Fields, name: string): QuickReplySet => ({
  name: text(fields, "name") || name,
  disableSend: flag(fields, "disableSend", false),
  placeBeforeInput: flag(fields, "placeBeforeInput", false),
  injectInput: flag(fields, "injectInput", false),
  color: maybe(fields, "color") ?? TRANSPARENT,
  onlyBorderColor: flag(fields, "onlyBorderColor", false),
  replies: objects(fields.qrList).map(replyOf),
  idIndex: count(fields, "idIndex", 0),
  kept: fields,
});

const linkFields = (link: ContextLink): Fields => ({
  ...link.kept,
  set: link.set,
  isChained: link.isChained,
});

const replyFields = (reply: Reply): Fields => {
  const { id: _id, icon: _icon, ...rest } = reply.kept;
  return {
    ...rest,
    ...(reply.id === null ? {} : { id: reply.id }),
    ...(reply.icon === null ? {} : { icon: reply.icon }),
    showLabel: reply.showLabel,
    label: reply.label,
    title: reply.title,
    message: reply.message,
    contextList: reply.contextList.map(linkFields),
    preventAutoExecute: reply.preventAutoExecute,
    isHidden: reply.isHidden,
    executeOnStartup: reply.executeOnStartup,
    executeOnUser: reply.executeOnUser,
    executeOnAi: reply.executeOnAi,
    executeOnChatChange: reply.executeOnChatChange,
    executeOnGroupMemberDraft: reply.executeOnGroupMemberDraft,
    executeOnNewChat: reply.executeOnNewChat,
    executeBeforeGeneration: reply.executeBeforeGeneration,
    automationId: reply.automationId,
  };
};

/**
 * The set as the save route takes it: the keys the file carried, and the keys
 * of `QuickReplySet.toJSON` over them. The route sets `name` from its path.
 */
export const fieldsOf = (set: QuickReplySet): Fields => ({
  ...set.kept,
  version: VERSION,
  name: set.name,
  disableSend: set.disableSend,
  placeBeforeInput: set.placeBeforeInput,
  injectInput: set.injectInput,
  color: set.color,
  onlyBorderColor: set.onlyBorderColor,
  qrList: set.replies.map(replyFields),
  idIndex: set.idIndex,
});

/**
 * The set with one more reply at the end, numbered as `addQuickReply` numbers
 * one: past both `idIndex` and every id in use, then counted on once more
 * (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/QuickReplySet.js#L208>).
 */
export const withReply = (set: QuickReplySet, label: string): QuickReplySet => {
  const used = set.replies.reduce((most, reply) => Math.max(most, reply.id ?? 0), 0);
  const id = Math.max(set.idIndex, used) + 1;
  return {
    ...set,
    replies: [...set.replies, { ...freshReply, id: id + 1, label }],
    idIndex: id + 1,
  };
};
