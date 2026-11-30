import { Command, UiSchema } from "@effect/ui";
import { Effect, Predicate, Schema, Stream } from "effect";
import type { Assistant_Said, Assistant_Streamed } from "../../api/generated.ts";
import { explain, Taverne, withReason } from "../../api/Taverne.ts";
import { CharactersTag } from "../../queries/tags.ts";
import { type Choice, Proposal } from "./conversation.ts";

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
    case "proposal":
      return AssistantMessage.ReceivedProposal({
        proposal: {
          id: data.id,
          target:
            data.target.card === undefined || data.target.card === null
              ? { area: "character" }
              : { area: "character", card: data.target.card },
          title: data.title,
          summary: data.summary,
          fields: data.fields.map(({ key, before, after }) => ({ key, before, after })),
        },
      });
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
  },
  success: AssistantMessage,
  stream: true,
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ messages, card }) =>
        taverne
          .askAssistantSse({
            payload: {
              messages: messages as ReadonlyArray<Assistant_Said>,
              ...(card === null ? {} : { card }),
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
  invalidates: () => [CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ id, proposal, kept }) =>
        withReason(
          taverne.applyAssistantChange({
            payload: {
              target:
                proposal.target.card === undefined
                  ? { area: proposal.target.area }
                  : { area: proposal.target.area, card: proposal.target.card },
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
