import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Media_Look, type Media_LookChange, Media_LookKind } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { SettingsTag } from "../../tags.ts";

/** How the HTML a reply draws looks: in Taverne's theme, or as the reply wrote it. */
export const MessageLook = Media_LookKind;
export type MessageLook = typeof MessageLook.Type;

/** Partial update fields for reply display preferences shared across Chat and Settings commands. */
export const MessageLookChangeArgs = {
  look: Schema.optional(MessageLook),
  showThinking: Schema.optional(Schema.Boolean),
  showInternalStates: Schema.optional(Schema.Boolean),
  showCost: Schema.optional(Schema.Boolean),
};

export interface MessageLookChange {
  readonly look?: MessageLook | undefined;
  readonly showThinking?: boolean | undefined;
  readonly showInternalStates?: boolean | undefined;
  readonly showCost?: boolean | undefined;
}

/** Builds the `PUT /api/media/look` payload from any subset of display preferences. */
export const messageLookPayload = ({
  look,
  showThinking,
  showInternalStates,
  showCost,
}: MessageLookChange): Media_LookChange => ({
  ...(look === undefined ? {} : { look }),
  ...(showThinking === undefined ? {} : { show_thinking: showThinking }),
  ...(showInternalStates === undefined ? {} : { show_internal_states: showInternalStates }),
  ...(showCost === undefined ? {} : { show_cost: showCost }),
});

/** How replies drawn in HTML look, the same on every device. */
export class ReadMessageLook extends Query.Service<ReadMessageLook>()("queries/ReadMessageLook", {
  success: Media_Look,
  error: Schema.String,
  staleTime: "5 minutes",
  tags: [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.showMessageLook(undefined));
    }),
  );
}
