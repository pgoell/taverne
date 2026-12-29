import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Media_Look, Media_LookKind } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { SettingsTag } from "../../tags.ts";

/** How the HTML a reply draws looks: in Taverne's theme, or as the reply wrote it. */
export const MessageLook = Media_LookKind;
export type MessageLook = typeof MessageLook.Type;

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
