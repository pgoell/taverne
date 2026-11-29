import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Speech_Settings } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { SettingsTag } from "../tags.ts";

/** The speech settings, each at SillyTavern's default where `settings.json` holds none. */
export class ReadSpeech extends Query.Service<ReadSpeech>()("queries/ReadSpeech", {
  success: Speech_Settings,
  error: Schema.String,
  staleTime: "1 minute",
  tags: [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.showSpeechSettings(undefined));
    }),
  );
}
