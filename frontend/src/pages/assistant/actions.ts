import { Command, Query, UiSchema } from "@effect/ui";
import { Effect, Predicate, Schema, Stream } from "effect";
import { HttpClientError } from "effect/http";
import type { Assistant_Said, Assistant_Streamed } from "../../api/generated.ts";
import { explain, Taverne, withReason } from "../../api/Taverne.ts";
import { AssistantTag } from "../../queries/tags.ts";
import { type Choice, effectiveAfter, mergeConflictTurns, Proposal, Turn } from "./conversation.ts";
import { tagsOf, targetOf } from "./proposal/targets.ts";

export const AssistantMessage = UiSchema.TaggedEnum({
  UpdatedDraft: { text: Schema.String },
  RequestedSend: {},
  ClickedSuggestion: { text: Schema.String },
  ClickedNewConversation: {},
  PickedModel: { model: Schema.NullOr(Schema.String) },
  ClearedScope: {},
  ToggledField: { id: Schema.String, key: Schema.String, kept: Schema.Boolean },
  StartedEditField: { id: Schema.String, key: Schema.String },
  UpdatedEditDraft: { text: Schema.String },
  SavedEditField: {},
  CancelledEditField: {},
  KeptExistingListItems: { id: Schema.String, key: Schema.String },
  ToggledDiffMode: { id: Schema.String, key: Schema.String },
  ToggledFieldExpand: { id: Schema.String, key: Schema.String },
  ToggledProposalExpand: { id: Schema.String },
  ClickedApply: { id: Schema.String },
  ClickedApplyAll: { ids: Schema.Array(Schema.String) },
  ClickedDismiss: { id: Schema.String },
  ClickedReopen: { id: Schema.String },
  ReceivedText: { text: Schema.String },
  ReceivedReasoning: {},
  ReceivedCall: { shown: Schema.String, error: Schema.NullOr(Schema.String) },
  ReceivedProposal: { proposal: Proposal },
  EndedAnswer: {},
  FailedAnswer: { reason: Schema.String },
  SucceededApply: {
    id: Schema.String,
    written: Schema.String,
    appliedKeys: Schema.Array(Schema.String),
  },
  FailedApply: { id: Schema.String, reason: Schema.String },
  ClickedStop: {},
  ChangedStoredConversation: {},
  SucceededSaveConversation: {
    revision: Schema.String,
    merged: Schema.NullOr(Schema.Array(Turn)),
  },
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
    group: Schema.NullOr(Schema.String),
    chat: Schema.NullOr(Schema.String),
    world: Schema.NullOr(Schema.String),
    model: Schema.NullOr(Schema.String),
  },
  success: AssistantMessage,
  stream: true,
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ messages, card, group, chat, world, model }) =>
        taverne
          .askAssistantSse({
            payload: {
              messages: messages as ReadonlyArray<Assistant_Said>,
              ...(card === null ? {} : { card }),
              ...(group === null ? {} : { group }),
              ...(chat === null ? {} : { chat }),
              ...(world === null ? {} : { world }),
              ...(model === null ? {} : { model }),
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

/** Writes the fields of a proposal the user kept, serialized one at a time. */
export class ApplyChange extends Command.Service<ApplyChange>()("assistant/ApplyChange", {
  args: {
    id: Schema.String,
    proposal: Proposal,
    kept: Schema.Array(Schema.String),
    edits: Schema.optionalKey(Schema.Record(Schema.String, Schema.Json)),
  },
  success: AssistantMessage,
  mode: "queue",
  invalidates: ({ proposal }) => tagsOf(proposal.target),
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ id, proposal, kept, edits }) => {
        const stub: Choice = {
          proposal,
          kept,
          standing: "applying",
          error: "",
          written: null,
          ...(edits === undefined ? {} : { edits }),
        };
        const fields = proposal.fields
          .filter((field) => kept.includes(field.key))
          .map((field) => ({
            key: field.key,
            before: field.before,
            after: effectiveAfter(stub, field),
          }));
        return withReason(
          taverne.applyAssistantChange({
            payload: { target: proposal.target, fields },
          }),
        ).pipe(
          Effect.match({
            onSuccess: ({ target }) =>
              AssistantMessage.SucceededApply({ id, written: target, appliedKeys: kept }),
            onFailure: (reason) => AssistantMessage.FailedApply({ id, reason }),
          }),
        );
      };
    }),
  );
}

export const applying = (choice: Choice) =>
  ApplyChange.make({
    id: choice.proposal.id,
    proposal: choice.proposal,
    kept: choice.kept,
    ...(choice.edits === undefined ? {} : { edits: choice.edits }),
  });

/** The conversation as the server keeps it, for every device to show. */
export const Stored = Schema.Struct({ turns: Schema.Array(Turn), revision: Schema.String });
export type Stored = typeof Stored.Type;

const decodeTurns = Schema.decodeUnknownEffect(Schema.Array(Turn));

const scopeParams = (scope: string | null) => (scope === null ? undefined : { params: { scope } });

/** The conversation saved last for `scope`, its turns read as this page writes them. */
export class ReadConversation extends Query.Service<ReadConversation>()(
  "assistant/ReadConversation",
  {
    args: { scope: Schema.NullOr(Schema.String) },
    success: Stored,
    error: Schema.String,
    staleTime: "30 seconds",
    tags: [AssistantTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ scope }) =>
        withReason(
          taverne
            .readAssistantConversation(scopeParams(scope))
            .pipe(
              Effect.flatMap(({ turns, revision }) =>
                Effect.map(decodeTurns(turns), (read) => ({ turns: read, revision })),
              ),
            ),
        );
    }),
  );
}

const isConflict = (failure: unknown): boolean =>
  (failure instanceof HttpClientError.HttpClientError && failure.response?.status === 409) ||
  (Predicate.hasProperty(failure, "_tag") && failure._tag === "SaveAssistantConversation409");

/**
 * Saves the conversation over revision `base`. On 409 Conflict, reads the
 * remote turns and merges resolved proposal states before saving so another
 * device's applies/dismissals are not silently lost.
 */
export class SaveConversation extends Command.Service<SaveConversation>()(
  "assistant/SaveConversation",
  {
    args: {
      scope: Schema.NullOr(Schema.String),
      turns: Schema.Array(Turn),
      base: Schema.String,
    },
    success: AssistantMessage,
    mode: "queue",
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      const save = (scope: string | null, turns: ReadonlyArray<Turn>, base: string) =>
        taverne.saveAssistantConversation({
          ...(scope === null ? {} : { params: { scope } }),
          payload: { turns, base },
        });
      return ({ scope, turns, base }) =>
        save(scope, turns, base).pipe(
          Effect.map(({ revision }) => ({ revision, merged: null as ReadonlyArray<Turn> | null })),
          Effect.catchIf(isConflict, () =>
            taverne.readAssistantConversation(scopeParams(scope)).pipe(
              Effect.flatMap(({ turns: remoteRaw, revision }) =>
                decodeTurns(remoteRaw).pipe(
                  Effect.map((remote) => mergeConflictTurns(remote, turns)),
                  Effect.flatMap((merged) =>
                    save(scope, merged, revision).pipe(
                      Effect.map(({ revision: nextRevision }) => ({
                        revision: nextRevision,
                        merged,
                      })),
                    ),
                  ),
                ),
              ),
            ),
          ),
          withReason,
          Effect.match({
            onSuccess: ({ revision, merged }) =>
              AssistantMessage.SucceededSaveConversation({ revision, merged }),
            onFailure: (reason) => AssistantMessage.FailedSaveConversation({ reason }),
          }),
        );
    }),
  );
}
