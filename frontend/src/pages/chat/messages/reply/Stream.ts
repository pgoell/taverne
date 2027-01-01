import { Command } from "@effect/ui";
import { Effect, Predicate, Schema, Stream } from "effect";
import {
  Attachments_Medium,
  type Reply_CacheBreak,
  type Reply_GroupStreamed,
} from "../../../../api/generated.ts";
import { connectionLost, explain, Taverne } from "../../../../api/Taverne.ts";
import { byOwner, Owner } from "../../../../queries/chats/Owner.ts";
import { ChatsTag } from "../../../../queries/tags.ts";
import { ChatPageMessage } from "../../actions.ts";
import { originLabel } from "../../page/panels/PromptPanel.ts";
import { awaitReplyFlush, paceStream, triggerReplyFlush } from "./pace.ts";

const Chat = { owner: Owner, chat: Schema.String };

const formatCacheBreak = (found: Reply_CacheBreak | null | undefined): string | null => {
  if (found === null || found === undefined) return null;
  const was = originLabel(found.was);
  const now =
    found.now === null || found.now === undefined ? "prompt ended earlier" : originLabel(found.now);
  return was === now
    ? `Prompt cache missed at section #${found.at + 1} (${was} changed).`
    : `Prompt cache missed at section #${found.at + 1} (was ${was}, now ${now}).`;
};

const toMessage =
  (group: boolean, auto: boolean) =>
  (data: Reply_GroupStreamed): ChatPageMessage | undefined => {
    switch (data.type) {
      case "saved":
        return ChatPageMessage.SavedMessage({ revision: data.revision });
      case "tools":
        return ChatPageMessage.CalledTools({ revision: data.revision, index: data.index });
      case "text":
        return ChatPageMessage.ReceivedText({ text: data.text });
      case "reasoning":
        return ChatPageMessage.ReceivedReasoning({ text: data.text });
      case "done": {
        const ended = {
          revision: data.revision,
          error: data.error?.message ?? null,
          cacheBreak: formatCacheBreak(data.cache_break),
        };
        return group
          ? ChatPageMessage.FinishedTurn(ended)
          : ChatPageMessage.FinishedReply({
              ...ended,
              text: data.text ?? null,
            });
      }
      case "speaker":
        return ChatPageMessage.ReceivedSpeaker({ member: data.member, name: data.name });
      case "round":
        return auto
          ? undefined
          : ChatPageMessage.FinishedReply({
              revision: data.revision,
              error: null,
              text: null,
              cacheBreak: null,
            });
      case "failed":
        return ChatPageMessage.EndedReply({ error: data.message });
      default:
        return undefined;
    }
  };

const replyStreamKey = (owner: Owner, chat: string) =>
  byOwner(owner, {
    card: (card) => `card:${card}:${chat}`,
    group: (group) => `group:${group}:${chat}`,
  });

const flushesPacing = (message: ChatPageMessage): boolean => {
  switch (message._tag) {
    case "FailedReply":
    case "LostReply":
      return true;
    case "FinishedReply":
    case "FinishedTurn":
    case "EndedReply":
      return message.error !== null;
    default:
      return false;
  }
};

export interface ReplyRequest {
  readonly owner: Owner;
  readonly chat: string;
  readonly revision: string;
  readonly kind: "send" | "regenerate" | "swipe" | "continue" | "impersonate";
  readonly text: string;
  readonly member: string | null;
  readonly auto: boolean;
  readonly media: ReadonlyArray<{
    readonly url: string;
    readonly type: typeof Attachments_Medium.Type;
  }>;
}

/** Opens the reply SSE stream for `taverne` and paces its prose chunks into `ChatPageMessage`s. */
export const openReplyStream = (
  taverne: typeof Taverne.Service,
  { owner, chat, revision, kind, text, member, auto, media }: ReplyRequest,
): Stream.Stream<ChatPageMessage> => {
  const sent = { revision, kind, text, attachments: { media } };
  const raw = byOwner<Stream.Stream<{ readonly data: Reply_GroupStreamed }, unknown>>(owner, {
    card: (card) => taverne.replySse(card, chat, { payload: sent }),
    group: (group) =>
      taverne.groupReplySse(group, chat, {
        payload: { ...sent, auto, ...(member === null ? {} : { member }) },
      }),
  }).pipe(
    Stream.map(({ data }) => toMessage("group" in owner, auto)(data)),
    Stream.filter(Predicate.isNotUndefined),
    Stream.concat(Stream.make(ChatPageMessage.EndedReply({ error: null }))),
    Stream.catch(
      (failure): Stream.Stream<ChatPageMessage> =>
        connectionLost(failure)
          ? Stream.make(ChatPageMessage.LostReply())
          : Stream.fromEffect(
              Effect.map(explain(failure), (reason) => ChatPageMessage.FailedReply({ reason })),
            ),
    ),
  );
  return paceStream(raw, {
    textOf: (message) => (message._tag === "ReceivedText" ? message.text : undefined),
    makeText: (chunk) => ChatPageMessage.ReceivedText({ text: chunk }),
    immediate: (message) => message._tag === "SavedMessage",
    flushOn: flushesPacing,
    flush: awaitReplyFlush(replyStreamKey(owner, chat)),
  });
};

/** Streams a character or group reply over SSE with readable prose pacing and instant tracker flushing. */
export class StreamReply extends Command.Service<StreamReply>()("chat/StreamReply", {
  args: {
    ...Chat,
    revision: Schema.String,
    kind: Schema.Literals(["send", "regenerate", "swipe", "continue", "impersonate"]),
    text: Schema.String,
    member: Schema.NullOr(Schema.String),
    auto: Schema.Boolean,
    media: Schema.Array(Schema.Struct({ url: Schema.String, type: Attachments_Medium })),
  },
  success: ChatPageMessage,
  stream: true,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return (args) => openReplyStream(taverne, args);
    }),
  );
}

/** Flushes any buffered paced reply text and asks the server to stop generating. */
export class StopReply extends Command.Service<StopReply>()("chat/StopReply", { args: Chat }) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat }) =>
        Effect.sync(() => {
          triggerReplyFlush(replyStreamKey(owner, chat));
        }).pipe(
          Effect.andThen(
            byOwner<Effect.Effect<void, unknown>>(owner, {
              card: (card) => taverne.stopReply(card, chat, undefined),
              group: (group) => taverne.stopGroupReply(group, chat, undefined),
            }).pipe(Effect.ignore),
          ),
        );
    }),
  );
}
