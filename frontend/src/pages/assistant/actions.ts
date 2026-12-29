import { Command, Query, UiSchema } from "@effect/ui";
import { Effect, Predicate, Schema, Stream } from "effect";
import { HttpClientError } from "effect/http";
import type { Assistant_Said, Assistant_Streamed } from "../../api/generated.ts";
import { explain, Taverne, withReason } from "../../api/Taverne.ts";
import { AssistantTag } from "../../queries/tags.ts";
import { type Choice, Proposal, Turn } from "./conversation.ts";
import { tagsOf, targetOf } from "./targets.ts";

export const AssistantMessage = UiSchema.TaggedEnum({
  UpdatedDraft: { text: Schema.String },
  RequestedSend: {},
  ClickedSuggestion: { text: Schema.String },
  ClickedNewConversation: {},
  ToggledField: { id: Schema.String, key: Schema.String, kept: Schema.Boolean },
  ClickedApply: { id: Schema.String },
  ClickedDismiss: { id: Schema.String },
  ReceivedText: { text: Schema.String },
  ReceivedReasoning: {},
  ReceivedCall: { shown: Schema.String, error: Schema.NullOr(Schema.String) },
  ReceivedProposal: { proposal: Proposal },
  EndedAnswer: {},
  FailedAnswer: { reason: Schema.String },
  SucceededApply: { id: Schema.String, written: Schema.String },
  FailedApply: { id: Schema.String, reason: Schema.String },
  ClickedStop: {},
  ChangedStoredConversation: {},
  SucceededSaveConversation: { revision: Schema.String },
  FailedSaveConversation: { reason: Schema.String },
});
export type AssistantMessage = typeof AssistantMessage.Type;

const toMessage = (data: Assistant_Streamed): AssistantMessage | undefined => {
  switch (data.type) {
    case "text":
      return AssistantMessage.ReceivedText({ text: data.text });
    case "reasoning":
      return AssistantMessage.ReceivedReasoning();
    case "tool":
      return AssistantMessage.ReceivedCall({ shown: data.shown, error: data.error ?? null });
    case "proposal": {
      const target = targetOf(data.target);
      return target === undefined
        ? undefined
        : AssistantMessage.ReceivedProposal({
            proposal: {
              id: data.id,
              target,
              title: data.title,
              summary: data.summary,
              fields: data.fields.map(({ key, before, after }) => ({ key, before, after })),
            },
          });
    }
    case "done":
      return AssistantMessage.EndedAnswer();
    case "error":
      return AssistantMessage.FailedAnswer({ reason: data.message });
    default:
      return undefined;
  }
};

/**
 * Asks the assistant and brings back its answer as it arrives. The stream is
 * the answer: leaving the page closes it, which stops the answer on the
 * server.
 */
export class AskAssistant extends Command.Service<AskAssistant>()("assistant/AskAssistant", {
  args: {
    messages: Schema.Array(Schema.Struct({ role: Schema.String, text: Schema.String })),
    card: Schema.NullOr(Schema.String),
    chat: Schema.NullOr(Schema.String),
    world: Schema.NullOr(Schema.String),
  },
  success: AssistantMessage,
  stream: true,
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ messages, card, chat, world }) =>
        taverne
          .askAssistantSse({
            payload: {
              messages: messages as ReadonlyArray<Assistant_Said>,
              ...(card === null ? {} : { card }),
              ...(chat === null ? {} : { chat }),
              ...(world === null ? {} : { world }),
            },
          })
          .pipe(
            Stream.map(({ data }) => toMessage(data)),
            Stream.filter(Predicate.isNotUndefined),
            Stream.catch((failure) =>
              Stream.fromEffect(
                Effect.map(explain(failure), (reason) => AssistantMessage.FailedAnswer({ reason })),
              ),
            ),
          );
    }),
  );
}

/** Writes the fields of a proposal the user kept. */
export class ApplyChange extends Command.Service<ApplyChange>()("assistant/ApplyChange", {
  args: { id: Schema.String, proposal: Proposal, kept: Schema.Array(Schema.String) },
  success: AssistantMessage,
  invalidates: ({ proposal }) => tagsOf(proposal.target),
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ id, proposal, kept }) =>
        withReason(
          taverne.applyAssistantChange({
            payload: {
              target: proposal.target,
              fields: proposal.fields.filter((field) => kept.includes(field.key)),
            },
          }),
        ).pipe(
          Effect.match({
            onSuccess: ({ target }) => AssistantMessage.SucceededApply({ id, written: target }),
            onFailure: (reason) => AssistantMessage.FailedApply({ id, reason }),
          }),
        );
    }),
  );
}

export const applying = (choice: Choice) =>
  ApplyChange.make({ id: choice.proposal.id, proposal: choice.proposal, kept: choice.kept });

/** The conversation as the server keeps it, for every device to show. */
export const Stored = Schema.Struct({ turns: Schema.Array(Turn), revision: Schema.String });
export type Stored = typeof Stored.Type;

const decodeTurns = Schema.decodeUnknownEffect(Schema.Array(Turn));

/** The conversation saved last, its turns read as this page writes them. */
export class ReadConversation extends Query.Service<ReadConversation>()(
  "assistant/ReadConversation",
  { success: Stored, error: Schema.String, staleTime: "30 seconds", tags: [AssistantTag] },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () =>
        withReason(
          taverne
            .readAssistantConversation(undefined)
            .pipe(
              Effect.flatMap(({ turns, revision }) =>
                Effect.map(decodeTurns(turns), (read) => ({ turns: read, revision })),
              ),
            ),
        );
    }),
  );
}

const isConflict = (failure: unknown) =>
  failure instanceof HttpClientError.HttpClientError && failure.response?.status === 409;

/**
 * Saves the conversation over revision `base`. When another device saved
 * since, this one's save is the later and wins.
 */
export class SaveConversation extends Command.Service<SaveConversation>()(
  "assistant/SaveConversation",
  {
    args: { turns: Schema.Array(Turn), base: Schema.String },
    success: AssistantMessage,
    mode: "queue",
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      const save = (turns: ReadonlyArray<Turn>, base: string) =>
        taverne.saveAssistantConversation({ payload: { turns, base } });
      return ({ turns, base }) =>
        save(turns, base).pipe(
          Effect.catchIf(isConflict, () =>
            Effect.flatMap(taverne.readAssistantConversation(undefined), ({ revision }) =>
              save(turns, revision),
            ),
          ),
          withReason,
          Effect.match({
            onSuccess: ({ revision }) => AssistantMessage.SucceededSaveConversation({ revision }),
            onFailure: (reason) => AssistantMessage.FailedSaveConversation({ reason }),
          }),
        );
    }),
  );
}
