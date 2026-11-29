import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Quick_replies_Setup } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { QuickRepliesTag, SettingsTag } from "../../tags.ts";

/** The switches of the quick reply bar and the sets every chat shows. */
export class ReadQuickReplySettings extends Query.Service<ReadQuickReplySettings>()(
  "queries/ReadQuickReplySettings",
  {
    success: Quick_replies_Setup,
    error: Schema.String,
    staleTime: "30 seconds",
    tags: [QuickRepliesTag, SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.readQuickReplySettings(undefined));
    }),
  );
}
