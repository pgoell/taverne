import type { Schema } from "effect";

const units: ReadonlyArray<readonly [string, number]> = [
  ["y", 365 * 24 * 3600],
  ["w", 7 * 24 * 3600],
  ["d", 24 * 3600],
  ["h", 3600],
  ["m", 60],
];

/** A chat date in epoch milliseconds, or `NaN` for one that does not parse. */
export const timeOf = (date: Schema.Json): number =>
  typeof date === "number" ? date : typeof date === "string" ? Date.parse(date) : Number.NaN;

/**
 * How long ago a chat date was, as `just now`, `2m ago` or `3d ago`: an empty string for a date
 * that does not parse. SillyTavern files hold ISO times, older ones other
 * text or epoch milliseconds.
 */
export const ago = (date: Schema.Json, now: number = Date.now()): string => {
  const time = timeOf(date);
  if (Number.isNaN(time)) return "";
  const seconds = Math.max(0, (now - time) / 1000);
  const unit = units.find(([, size]) => seconds >= size);
  return unit === undefined ? "just now" : `${Math.floor(seconds / unit[1])}${unit[0]} ago`;
};
