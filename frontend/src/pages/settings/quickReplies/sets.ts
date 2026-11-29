import { Schema } from "effect";
import type { Quick_replies_Shown } from "../../../api/generated.ts";
import type { QuickReplySet, Reply } from "../../../queries/extensions/quickReplies/Set.ts";

/** A set list as the pickers edit it: which sets, and whose buttons show. */
export type Listed = ReadonlyArray<Quick_replies_Shown>;

/** The text fields of one quick reply. `icon` empty means the reply has none. */
export const ReplyText = Schema.Literals(["label", "title", "message", "automationId", "icon"]);
export type ReplyText = typeof ReplyText.Type;

/** The switches of one quick reply, the seven triggers among them. */
export const ReplyFlag = Schema.Literals([
  "showLabel",
  "isHidden",
  "preventAutoExecute",
  "executeOnStartup",
  "executeOnUser",
  "executeOnAi",
  "executeOnChatChange",
  "executeOnGroupMemberDraft",
  "executeOnNewChat",
  "executeBeforeGeneration",
]);
export type ReplyFlag = typeof ReplyFlag.Type;

/** The switches of one set. */
export const SetFlag = Schema.Literals([
  "disableSend",
  "placeBeforeInput",
  "injectInput",
  "onlyBorderColor",
]);
export type SetFlag = typeof SetFlag.Type;

const moved = <A>(list: ReadonlyArray<A>, at: number, by: -1 | 1): ReadonlyArray<A> => {
  const to = at + by;
  const from = list[at];
  const other = list[to];
  if (from === undefined || other === undefined) return list;
  const next = [...list];
  next[at] = other;
  next[to] = from;
  return next;
};

const replaced = <A>(list: ReadonlyArray<A>, at: number, change: (one: A) => A) =>
  list.map((one, index) => (index === at ? change(one) : one));

/** The list with `set` at the end, its buttons shown, unless it is already in it. */
export const withSet = (list: Listed, set: string): Listed =>
  list.some((shown) => shown.set === set) ? list : [...list, { set, is_visible: true }];

export const withoutSet = (list: Listed, at: number): Listed =>
  list.filter((_shown, index) => index !== at);

export const movedSet = (list: Listed, at: number, by: -1 | 1): Listed => moved(list, at, by);

export const shownSet = (list: Listed, at: number, visible: boolean): Listed =>
  replaced(list, at, (shown) => ({ ...shown, is_visible: visible }));

/** The sets a list does not hold yet, which its add control offers. */
/** Whether a new set called `name` would land on a set already there, which the server's save would overwrite. Case is ignored, as a file system may ignore it. */
export const isTaken = (names: ReadonlyArray<string>, name: string): boolean =>
  names.some((held) => held.toLowerCase() === name.toLowerCase());

export const unpickedOf = (list: Listed, names: ReadonlyArray<string>): ReadonlyArray<string> =>
  names.filter((name) => !list.some((shown) => shown.set === name));

export const withoutReply = (set: QuickReplySet, at: number): QuickReplySet => ({
  ...set,
  replies: set.replies.filter((_reply, index) => index !== at),
});

export const movedReply = (set: QuickReplySet, at: number, by: -1 | 1): QuickReplySet => ({
  ...set,
  replies: moved(set.replies, at, by),
});

/** The set with one of a reply's text fields written. */
export const withReplyText = (
  set: QuickReplySet,
  at: number,
  field: ReplyText,
  text: string,
): QuickReplySet => ({
  ...set,
  replies: replaced(set.replies, at, (reply) =>
    field === "icon" ? { ...reply, icon: text === "" ? null : text } : { ...reply, [field]: text },
  ),
});

export const withReplyFlag = (
  set: QuickReplySet,
  at: number,
  field: ReplyFlag,
  on: boolean,
): QuickReplySet => ({
  ...set,
  replies: replaced(set.replies, at, (reply) => ({ ...reply, [field]: on })),
});

/** The set with one more set linked into a reply's context menu. */
export const withContextLink = (set: QuickReplySet, at: number, name: string): QuickReplySet => ({
  ...set,
  replies: replaced(set.replies, at, (reply) =>
    reply.contextList.some((link) => link.set === name)
      ? reply
      : {
          ...reply,
          contextList: [...reply.contextList, { set: name, isChained: false, kept: {} }],
        },
  ),
});

export const withoutContextLink = (
  set: QuickReplySet,
  at: number,
  which: number,
): QuickReplySet => ({
  ...set,
  replies: replaced(set.replies, at, (reply) => ({
    ...reply,
    contextList: reply.contextList.filter((_link, index) => index !== which),
  })),
});

export const withContextChained = (
  set: QuickReplySet,
  at: number,
  which: number,
  chained: boolean,
): QuickReplySet => ({
  ...set,
  replies: replaced(set.replies, at, (reply) => ({
    ...reply,
    contextList: replaced(reply.contextList, which, (link) => ({ ...link, isChained: chained })),
  })),
});

/** Whether a reply runs on its own, which the editor marks on its row. */
export const runsItself = (reply: Reply): boolean =>
  reply.executeOnStartup ||
  reply.executeOnUser ||
  reply.executeOnAi ||
  reply.executeOnChatChange ||
  reply.executeOnGroupMemberDraft ||
  reply.executeOnNewChat ||
  reply.executeBeforeGeneration ||
  reply.automationId !== "";
