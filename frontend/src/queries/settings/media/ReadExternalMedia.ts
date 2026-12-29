import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Media_Choice, Media_External } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { SettingsTag } from "../../tags.ts";

/** What a card settles about external media for itself, over the switch. */
export const MediaChoice = Media_Choice;
export type MediaChoice = typeof MediaChoice.Type;

/** Whether a message may load pictures, sound and video from another origin. */
export type MediaPolicy = "allowed" | "blocked";

/** Whether messages load media from another origin, and which cards settle it for themselves. */
export class ReadExternalMedia extends Query.Service<ReadExternalMedia>()(
  "queries/ReadExternalMedia",
  {
    success: Media_External,
    error: Schema.String,
    staleTime: "5 minutes",
    tags: [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () => withReason(taverne.showExternalMedia(undefined));
    }),
  );
}

/**
 * What `card` settles for itself: the allowed list first, as SillyTavern's
 * `isExternalMediaAllowed` of `public/scripts/chats.js` reads the two lists
 * (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/chats.js>).
 */
export const choiceOf = (external: Media_External, card: string): MediaChoice =>
  external.allowed.includes(card)
    ? "allowed"
    : external.forbidden.includes(card)
      ? "forbidden"
      : "global";

/**
 * Whether a chat of `card` loads media from another origin. A group settles
 * nothing of its own here, so it follows the switch. Until the settings have
 * arrived nothing loads, so a message never reaches out while the answer is
 * still on its way.
 */
/** What a chat does about media from another origin, and who can change that. */
export interface ChatMedia {
  readonly policy: MediaPolicy;
  /** The card a reader can allow media for; nothing in a group, which follows the switch alone. */
  readonly card: string | undefined;
}

export const policyOf = (
  external: Media_External | undefined,
  card: string | undefined,
): MediaPolicy => {
  if (external === undefined) return "blocked";
  if (card === undefined) return external.forbid ? "blocked" : "allowed";
  switch (choiceOf(external, card)) {
    case "allowed":
      return "allowed";
    case "forbidden":
      return "blocked";
    case "global":
      return external.forbid ? "blocked" : "allowed";
  }
};
