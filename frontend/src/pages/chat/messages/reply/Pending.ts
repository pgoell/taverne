import { Command } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Taverne, withReason } from "../../../../api/Taverne.ts";
import { byOwner, Owner } from "../../../../queries/chats/Owner.ts";
import type { Arriving } from "../../../../queries/chats/RemoteReply.ts";
import { type AskedKind, ChatPageMessage } from "../../actions.ts";
import type { Shown } from "../Controls.ts";
import { ChatPage, Message } from "../Message.ts";

/**
 * A reply this page asked for and shows before the page holds it: the user's
 * message, the turns a group's members already finished, and the one still
 * arriving. They stand at `base` and after, where the chat will hold them.
 */
export const Reply = Schema.Struct({
  user: Schema.NullOr(Message),
  earlier: Schema.Array(Message),
  streamed: Message,
  done: Schema.Boolean,
  base: Schema.Number,
  from: Schema.String,
  last: Schema.NullOr(Schema.String),
  revision: Schema.NullOr(Schema.String),
  auto: Schema.Boolean,
  /** Count of `earlier` turns already persisted before the latest tool round. */
  settled: Schema.optionalKey(Schema.Number),
  /** Original base index before tool rounds shifted `base` past tool messages. */
  origin: Schema.optionalKey(Schema.Number),
});
export type Reply = typeof Reply.Type;

const said = (message: Message) => message.mes !== "" || (message.extra?.reasoning ?? "") !== "";

/** The messages a reply adds from `reply.base` onward; a finished turn that said nothing was never saved. */
const tailOf = (reply: Reply): ReadonlyArray<Message> => {
  const settled = reply.settled ?? 0;
  return [
    ...(reply.origin === undefined && reply.user !== null ? [reply.user] : []),
    ...reply.earlier.slice(settled).filter(said),
    ...((reply.done && !said(reply.streamed)) || reply.streamed.name === ""
      ? []
      : [reply.streamed]),
  ];
};

const beforeOf = (reply: Reply): ReadonlyArray<Shown> => {
  const origin = reply.origin;
  if (origin === undefined) return [];
  const settled = reply.settled ?? 0;
  return [
    ...(reply.user === null ? [] : [reply.user]),
    ...reply.earlier.slice(0, settled).filter(said),
  ].map(
    (message, offset): Shown => ({
      key: String(origin + offset),
      index: origin + offset,
      message: unnamed(message),
      streaming: false,
      stored: false,
    }),
  );
};

/**
 * A group member's message without the `Name:` the model may open it with,
 * which the server takes off as it saves the turn.
 */
const unnamed = (message: Message): Message => {
  const prefix = `${message.name}:`;
  return message.original_avatar !== undefined && message.mes.startsWith(prefix)
    ? { ...message, mes: message.mes.slice(prefix.length).trimStart() }
    : message;
};

/** The turns a reply said, in order and as the chat shows them, for reading aloud. */
export const spokenTurns = (reply: Reply): ReadonlyArray<Message> =>
  [...reply.earlier, reply.streamed].filter((turn) => turn.mes !== "").map(unnamed);

/** Whether a reply is still arriving. */
export const streaming = (reply: Reply | null) => reply !== null && reply.revision === null;

/**
 * Whether a reply is on screen that the page does not show yet: still
 * arriving, or ended but not read back whole.
 */
export const replying = (reply: Reply | null, page: ChatPage | undefined) =>
  reply !== null &&
  (reply.revision === null ||
    page?.revision === reply.from ||
    (page !== undefined &&
      page.revision !== reply.revision &&
      page.total < reply.base + tailOf(reply).length));

const lastOf = (page: ChatPage) => page.messages[page.messages.length - 1];

const streamedFrom = (name: string, avatar?: string): Message => ({
  name,
  is_user: false,
  mes: "",
  send_date: Date.now(),
  ...(avatar === undefined ? {} : { original_avatar: avatar }),
});

const swipeOf = (message: Message): Message => {
  const swipes = message.swipes ?? [message.mes];
  return { ...message, mes: "", extra: {}, swipes: [...swipes, ""], swipe_id: swipes.length };
};

const continued = ({ extra, ...message }: Message): Message => {
  const { display_text: _shown, ...kept } = extra ?? {};
  return { ...message, extra: kept };
};

/**
 * Where a group's regenerated round starts, as the server's `last_round`
 * finds it: back to a user's or hidden message, or one of another round.
 */
const lastRound = (page: ChatPage): number => {
  const messages = page.messages;
  const wanted = lastOf(page)?.extra?.gen_id ?? null;
  let at = messages.length;
  while (at > 0) {
    const message = messages[at - 1];
    if (message === undefined || message.is_user === true || message.is_system === true) break;
    if (wanted === null) return page.start + at - 1;
    const own = message.extra?.gen_id ?? null;
    if (own !== wanted) break;
    at -= 1;
  }
  return page.start + at;
};

/** What starts a reply: who asks and how, the page it is asked at, and who answers. */
export interface Ask {
  readonly kind: "send" | AskedKind;
  readonly text: string;
  readonly page: ChatPage;
  /** The character who answers, or null in a group, where the server names each speaker. */
  readonly speaker: string | null;
  readonly user: string;
  readonly auto: boolean;
  readonly media?: ReadonlyArray<{ readonly url: string; readonly type?: string }>;
}

const userMessage = (ask: Ask): Message | null => {
  const text = ask.text.trim();
  const media = ask.media ?? [];
  if (text === "" && media.length === 0) return null;
  return {
    name: ask.user,
    is_user: true,
    mes: text,
    send_date: Date.now(),
    ...(media.length > 0 ? { extra: { media } } : {}),
  };
};

/** The reply an ask starts, or undefined when the chat has nothing for it to act on. */
export const started = (ask: Ask): Reply | undefined => {
  const { kind, page } = ask;
  const last = lastOf(page);
  const fresh = streamedFrom(ask.speaker ?? "");
  const reply = (base: number, streamed: Message, user: Message | null = null): Reply => ({
    user,
    earlier: [],
    streamed,
    done: false,
    base,
    from: page.revision,
    last: null,
    revision: null,
    auto: ask.auto,
  });
  if (kind === "send") return reply(page.total, fresh, userMessage(ask));
  if (last === undefined) return kind === "regenerate" ? reply(page.total, fresh) : undefined;
  const at = page.total - 1;
  switch (kind) {
    case "regenerate":
      if (last.is_user === true) return reply(page.total, fresh);
      return ask.speaker === null ? reply(lastRound(page), fresh) : reply(at, fresh);
    case "swipe":
      return last.is_user === true ? undefined : reply(at, swipeOf(last));
    case "continue":
      return reply(at, continued(last));
  }
};

/** The reply once a group names the member who speaks next. */
export const spokenBy = (reply: Reply, member: string, name: string): Reply => {
  if (reply.done) {
    return {
      ...reply,
      earlier: [...reply.earlier, reply.streamed],
      streamed: streamedFrom(name, member),
      done: false,
    };
  }
  return reply.streamed.name === ""
    ? { ...reply, streamed: { ...reply.streamed, name, original_avatar: member } }
    : reply;
};

/**
 * The reply after a tool round persists its calls at `index`: any finished
 * round text moves into `earlier`, `base` advances past the tool message, and
 * `streamed` resets for the next round.
 */
export const toolsCalled = (reply: Reply, index: number, revision: string): Reply => {
  const earlier = said(reply.streamed) ? [...reply.earlier, reply.streamed] : reply.earlier;
  return {
    ...reply,
    earlier,
    streamed: streamedFrom(reply.streamed.name, reply.streamed.original_avatar),
    done: false,
    base: index + 1,
    last: revision,
    settled: earlier.length,
    origin: reply.origin ?? reply.base,
  };
};

/** The reply once the turn arriving has ended at `revision`. */
export const turnEnded = (reply: Reply, revision: string): Reply => ({
  ...reply,
  done: true,
  last: revision,
});

/** The reply once it has ended at `revision`, or null when it changed nothing. */
export const ended = (reply: Reply | null, revision: string | null): Reply | null => {
  if (reply === null || reply.revision !== null) return reply;
  const at = revision ?? reply.last ?? reply.from;
  return at === reply.from ? null : { ...reply, done: true, revision: at };
};

/** Older messages loaded ahead of the latest page, pinned to `revision`. */
export const Earlier = Schema.Struct({
  revision: Schema.String,
  start: Schema.Number,
  messages: Schema.Array(Message),
});
export type Earlier = typeof Earlier.Type;

/** Fetches the page of messages ending before index `before`. */
export class LoadEarlier extends Command.Service<LoadEarlier>()("chat/LoadEarlier", {
  args: { owner: Owner, chat: Schema.String, before: Schema.Number },
  success: ChatPageMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, before }) => {
        const options = { params: { before, limit: 200 } };
        return byOwner<Effect.Effect<unknown, unknown>>(owner, {
          card: (card) => taverne.readChat(card, chat, options),
          group: (group) => taverne.readGroupChat(group, chat, options),
        }).pipe(
          Effect.flatMap(Schema.decodeUnknownEffect(ChatPage)),
          withReason,
          Effect.match({
            onSuccess: (page) =>
              ChatPageMessage.SucceededLoadEarlier({
                revision: page.revision,
                start: page.start,
                messages: page.messages,
              }),
            onFailure: (reason) => ChatPageMessage.FailedLoadEarlier({ reason }),
          }),
        );
      };
    }),
  );
}

/** Merges newly fetched older messages before any already-loaded older messages of the same revision. */
export const prependEarlier = (
  current: Earlier | null,
  loaded: {
    readonly revision: string;
    readonly start: number;
    readonly messages: ReadonlyArray<Message>;
  },
): Earlier => {
  if (current === null || current.revision !== loaded.revision) {
    return { revision: loaded.revision, start: loaded.start, messages: [...loaded.messages] };
  }
  const loadedEnd = loaded.start + loaded.messages.length;
  const kept = current.messages.filter((_, offset) => current.start + offset >= loadedEnd);
  return {
    revision: loaded.revision,
    start: loaded.start,
    messages: [...loaded.messages, ...kept],
  };
};

/** Pending deletion: one message, or every message from `index` onward when `from` is true. */
export interface PendingDelete {
  readonly index: number;
  readonly from: boolean;
}

const hiddenByDelete = (index: number, deleting: PendingDelete | null) =>
  deleting !== null && (deleting.from ? index >= deleting.index : index === deleting.index);

/** The messages to draw: any loaded older messages matching the current revision, the page, and any live reply. */
export const shownMessages = (
  page: ChatPage | undefined,
  reply: Reply | null,
  deleting: PendingDelete | null,
  earlier: Earlier | null = null,
): ReadonlyArray<Shown> => {
  const start = page?.start ?? 0;
  const freshEarlier =
    earlier !== null && page !== undefined && earlier.revision === page.revision ? earlier : null;
  const older =
    freshEarlier === null
      ? []
      : freshEarlier.messages
          .map(
            (message, offset): Shown => ({
              key: String(freshEarlier.start + offset),
              index: freshEarlier.start + offset,
              message,
              streaming: false,
              stored: true,
            }),
          )
          .filter(({ index }) => index < start && !hiddenByDelete(index, deleting));
  const stored = [
    ...older,
    ...(page?.messages ?? [])
      .map(
        (message, offset): Shown => ({
          key: String(start + offset),
          index: start + offset,
          message,
          streaming: false,
          stored: true,
        }),
      )
      .filter(({ index }) => !hiddenByDelete(index, deleting)),
  ];
  if (reply === null || !replying(reply, page)) return stored;
  const pending = [
    ...beforeOf(reply),
    ...tailOf(reply).map(
      (message, offset): Shown => ({
        key: String(reply.base + offset),
        index: reply.base + offset,
        message: unnamed(message),
        streaming: !reply.done && message === reply.streamed,
        stored: false,
      }),
    ),
  ];
  const startBase = reply.origin ?? reply.base;
  if (page === undefined || page.revision === reply.from)
    return [...stored.filter(({ index }) => index < startBase), ...pending];
  const live = pending.find((row) => row.streaming);
  const cutoff = live === undefined ? page.total : Math.min(page.total, live.index);
  return [
    ...stored.filter(({ index }) => index < cutoff),
    ...pending.filter(({ index }) => index >= cutoff),
  ];
};

/** The messages on screen, then the reply arriving from elsewhere while this page streams none. */
export const withRemote = (
  shown: ReadonlyArray<Shown>,
  page: ChatPage | undefined,
  arriving: Arriving | null,
): ReadonlyArray<Shown> => {
  if (arriving === null || page === undefined) return shown;
  return [
    ...shown,
    {
      key: "remote-reply",
      index: page.start + page.messages.length,
      message: {
        name: arriving.speaker,
        mes: arriving.text,
        ...(arriving.reasoning === "" ? {} : { extra: { reasoning: arriving.reasoning } }),
      },
      streaming: true,
      stored: false,
    },
  ];
};
