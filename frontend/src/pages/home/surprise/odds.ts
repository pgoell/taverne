/** A character the picker may land on, with what makes it more or less likely. */
export interface Candidate {
  readonly stem: string;
  readonly name: string;
  readonly fav: boolean;
  /**
   * When its last chat ended, in epoch milliseconds, or `null` when none is
   * among the recent chats the gallery lists.
   */
  readonly last: number | null;
}

const DAY = 24 * 3600 * 1000;

/** How many days away a character takes to come halfway back into favour. */
const HALF_LIFE = 5;

/** The odds of a character chatted a minute ago, against 1 for one with no recent chat. */
const FLOOR = 0.08;

const FAVOURITE = 1.5;

/**
 * How many recent picks sit out, so "Another" does not hand the same face
 * back; never more than half the gallery, so a small one does not turn into
 * a fixed rotation.
 */
export const REMEMBERED = 6;

/**
 * A character's odds: 1 for one with no recent chat, rising from `FLOOR` back
 * towards 1 as its last chat ages, half of the way after `HALF_LIFE` days,
 * and half again for a favourite.
 */
export const weightOf = (candidate: Candidate, now: number): number => {
  const away =
    candidate.last === null
      ? 1
      : 1 - 0.5 ** (Math.max(0, now - candidate.last) / (HALF_LIFE * DAY));
  return (FLOOR + (1 - FLOOR) * away) * (candidate.fav ? FAVOURITE : 1);
};

/**
 * The character a roll in [0, 1) lands on, by `weightOf`, leaving out the
 * recent picks in `drawn` while anyone else is left.
 */
export const draw = <C extends Candidate>(
  candidates: ReadonlyArray<C>,
  drawn: ReadonlyArray<string>,
  roll: number,
  now: number,
): C | undefined => {
  const fresh = candidates.filter(({ stem }) => !drawn.includes(stem));
  const pool = fresh.length > 0 ? fresh : candidates;
  const weights = pool.map((candidate) => weightOf(candidate, now));
  let left = roll * weights.reduce((sum, weight) => sum + weight, 0);
  for (const [at, candidate] of pool.entries()) {
    left -= weights[at] ?? 0;
    if (left < 0) return candidate;
  }
  return pool.at(-1);
};

/** The recent picks after `stem`, newest last: at most `REMEMBERED`, and half of `count`. */
export const remember = (
  drawn: ReadonlyArray<string>,
  stem: string,
  count: number,
): ReadonlyArray<string> => {
  const kept = Math.min(REMEMBERED, Math.floor(count / 2));
  return kept <= 0 ? [] : [...drawn.filter((one) => one !== stem), stem].slice(-kept);
};
