import type { Sd_Mode } from "../../../../api/generated.ts";

/** What each mode draws, by the trigger word the API and `/imagine` take. */
export const modeLabels: Record<Sd_Mode, string> = {
  free: "From a prompt",
  you: "The character",
  face: "Their face",
  me: "My persona",
  scene: "The whole story",
  last: "The last message",
  raw_last: "The last message, as written",
  background: "A background",
};

/**
 * The modes the composer menu offers. The two that take text of their own are
 * left to `/imagine`: a free prompt is the text, and the raw last message is
 * one a person picks knowing what it holds.
 */
export const offered: ReadonlyArray<Sd_Mode> = ["you", "face", "me", "scene", "last", "background"];
