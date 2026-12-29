import type { Schema } from "effect";

/** One contiguous segment of a text diff. */
export interface TextSegment {
  readonly kind: "same" | "add" | "del";
  readonly text: string;
}

/** One entry of a list diff. */
export interface ListDiffItem {
  readonly kind: "same" | "add" | "del";
  readonly value: Schema.Json;
}

/** Summary of changes between two list field values. */
export interface ListDiff {
  readonly items: ReadonlyArray<ListDiffItem>;
  readonly addedCount: number;
  readonly removedCount: number;
}

const MAX_WORD_TOKENS = 400;

const coalesce = (segments: ReadonlyArray<TextSegment>): ReadonlyArray<TextSegment> => {
  const out: Array<TextSegment> = [];
  for (const seg of segments) {
    if (seg.text === "") continue;
    const prev = out[out.length - 1];
    if (prev !== undefined && prev.kind === seg.kind) {
      out[out.length - 1] = { kind: prev.kind, text: prev.text + seg.text };
    } else {
      out.push(seg);
    }
  }
  return out;
};

const buildLcsTable = (a: ReadonlyArray<string>, b: ReadonlyArray<string>): Int32Array => {
  const m = a.length;
  const n = b.length;
  const dp = new Int32Array((m + 1) * (n + 1));
  const at = (i: number, j: number) => i * (n + 1) + j;
  for (let i = m - 1; i >= 0; i--) {
    for (let j = n - 1; j >= 0; j--) {
      dp[at(i, j)] =
        a[i] === b[j]
          ? (dp[at(i + 1, j + 1)] ?? 0) + 1
          : Math.max(dp[at(i + 1, j)] ?? 0, dp[at(i, j + 1)] ?? 0);
    }
  }
  return dp;
};

const lcsDiff = (
  a: ReadonlyArray<string>,
  b: ReadonlyArray<string>,
): ReadonlyArray<TextSegment> => {
  const m = a.length;
  const n = b.length;
  const dp = buildLcsTable(a, b);
  const at = (i: number, j: number) => i * (n + 1) + j;
  const segments: Array<TextSegment> = [];
  let i = 0;
  let j = 0;
  while (i < m && j < n) {
    const left = a[i] ?? "";
    const right = b[j] ?? "";
    if (left === right) {
      segments.push({ kind: "same", text: left });
      i++;
      j++;
    } else if ((dp[at(i + 1, j)] ?? 0) >= (dp[at(i, j + 1)] ?? 0)) {
      segments.push({ kind: "del", text: left });
      i++;
    } else {
      segments.push({ kind: "add", text: right });
      j++;
    }
  }
  for (; i < m; i++) segments.push({ kind: "del", text: a[i] ?? "" });
  for (; j < n; j++) segments.push({ kind: "add", text: b[j] ?? "" });
  return coalesce(segments);
};

const tokenizeWords = (text: string): ReadonlyArray<string> =>
  text.match(/\S+|\s+/g) ?? (text === "" ? [] : [text]);

const tokenizeLines = (text: string): ReadonlyArray<string> =>
  text.match(/[^\n]*\n|[^\n]+/g) ?? (text === "" ? [] : [text]);

/**
 * Computes a readable diff between `before` and `after`: word-level for normal
 * prose, falling back to line-level for very long fields to stay responsive.
 */
export const diffText = (before: string, after: string): ReadonlyArray<TextSegment> => {
  if (before === after) return before === "" ? [] : [{ kind: "same", text: before }];
  if (before === "") return [{ kind: "add", text: after }];
  if (after === "") return [{ kind: "del", text: before }];
  const wordsA = tokenizeWords(before);
  const wordsB = tokenizeWords(after);
  if (wordsA.length <= MAX_WORD_TOKENS && wordsB.length <= MAX_WORD_TOKENS) {
    return lcsDiff(wordsA, wordsB);
  }
  const linesA = tokenizeLines(before);
  const linesB = tokenizeLines(after);
  if (linesA.length <= MAX_WORD_TOKENS && linesB.length <= MAX_WORD_TOKENS) {
    return lcsDiff(linesA, linesB);
  }
  return [
    { kind: "del", text: before },
    { kind: "add", text: after },
  ];
};

const itemKey = (value: Schema.Json): string =>
  typeof value === "number" ? `n:${Number(value)}` : JSON.stringify(value);

/** Computes added, removed, and kept items between two list field values. */
export const diffList = (
  before: ReadonlyArray<Schema.Json>,
  after: ReadonlyArray<Schema.Json>,
): ListDiff => {
  const afterCounts = new Map<string, number>();
  for (const item of after) {
    const key = itemKey(item);
    afterCounts.set(key, (afterCounts.get(key) ?? 0) + 1);
  }
  const beforeCounts = new Map<string, number>();
  for (const item of before) {
    const key = itemKey(item);
    beforeCounts.set(key, (beforeCounts.get(key) ?? 0) + 1);
  }
  const items: Array<ListDiffItem> = [];
  let removedCount = 0;
  let addedCount = 0;
  const remainingAfter = new Map(afterCounts);
  for (const item of before) {
    const key = itemKey(item);
    const left = remainingAfter.get(key) ?? 0;
    if (left > 0) {
      remainingAfter.set(key, left - 1);
    } else {
      items.push({ kind: "del", value: item });
      removedCount++;
    }
  }
  const remainingBefore = new Map(beforeCounts);
  for (const item of after) {
    const key = itemKey(item);
    const left = remainingBefore.get(key) ?? 0;
    if (left > 0) {
      remainingBefore.set(key, left - 1);
      items.push({ kind: "same", value: item });
    } else {
      items.push({ kind: "add", value: item });
      addedCount++;
    }
  }
  return { items, addedCount, removedCount };
};

/**
 * Returns a list keeping every existing item from `before` while preserving
 * all additions from `after`, preventing accidental list-replacement drops.
 */
export const mergeKeepingExisting = (
  before: ReadonlyArray<Schema.Json>,
  after: ReadonlyArray<Schema.Json>,
): ReadonlyArray<Schema.Json> => {
  const seen = new Map<string, number>();
  const out: Array<Schema.Json> = [];
  for (const item of before) {
    const key = itemKey(item);
    seen.set(key, (seen.get(key) ?? 0) + 1);
    out.push(item);
  }
  for (const item of after) {
    const key = itemKey(item);
    const left = seen.get(key) ?? 0;
    if (left > 0) {
      seen.set(key, left - 1);
    } else {
      out.push(item);
    }
  }
  return out;
};
