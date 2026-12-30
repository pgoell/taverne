import type { Schema } from "effect";
import type { Chats_Summary } from "../../../../../api/generated.ts";
import { timeOf } from "../../../../../components/ago.ts";

/** How the chat history list orders its items. */
export type ChatSort = "recent" | "messages" | "name";

/** A branch or checkpoint tag parsed from a chat's file name. */
export interface ChatFork {
  readonly kind: "Branch" | "Checkpoint";
  readonly number: number;
}

/** A chat name cleaned up for display alongside any fork tag it carries. */
export interface ChatLabel {
  readonly title: string;
  readonly fork: ChatFork | null;
  readonly generated: boolean;
}

/** A named time bucket for grouping chats by recency. */
export type TimeBucket = "Today" | "Yesterday" | "This week" | "This month" | "Earlier";

const forkPattern = /^(.*) - (Branch|Checkpoint) #(\d+)$/;

/** Matches SillyTavern and taverne chat timestamps such as `2026-12-29@15h00m00s` or `2026-12-29 @15h 00m 00s 123ms`. */
const stampPattern =
  /^(\d{4})-(\d{1,2})-(\d{1,2})\s*@\s*(\d{1,2})h\s*(\d{1,2})m(?:\s*\d{1,2}s)?(?:\s*\d{1,3}ms)?$/;

const months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

const pad2 = (value: number) => String(value).padStart(2, "0");

const stripOwnerPrefix = (base: string, ownerName: string): string => {
  const trimmed = ownerName.trim();
  if (trimmed === "") return base;
  const prefix = `${trimmed} - `;
  if (base.length <= prefix.length) return base;
  return base.slice(0, prefix.length).toLowerCase() === prefix.toLowerCase()
    ? base.slice(prefix.length)
    : base;
};

const formatStamp = (text: string, now: number): string | null => {
  const match = stampPattern.exec(text.trim());
  if (match === null) return null;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const hour = Number(match[4]);
  const minute = Number(match[5]);
  const monthName = months[month - 1];
  if (monthName === undefined || day < 1 || day > 31 || hour > 23 || minute > 59) return null;
  const currentYear = new Date(now).getFullYear();
  return year === currentYear
    ? `${monthName} ${day}, ${pad2(hour)}:${pad2(minute)}`
    : `${monthName} ${day}, ${year}`;
};

/** Parses a raw chat file name into a readable title and optional branch/checkpoint tag. */
export const parseChatName = (
  name: string,
  ownerName: string,
  now: number = Date.now(),
): ChatLabel => {
  const forkMatch = forkPattern.exec(name);
  const fork: ChatFork | null =
    forkMatch === null
      ? null
      : {
          kind: forkMatch[2] === "Checkpoint" ? "Checkpoint" : "Branch",
          number: Number(forkMatch[3]),
        };
  const rawBase = forkMatch === null ? name : (forkMatch[1] ?? name);
  const withoutOwner = stripOwnerPrefix(rawBase, ownerName);
  const formattedStamp = formatStamp(withoutOwner, now);
  if (formattedStamp !== null) {
    return { title: formattedStamp, fork, generated: true };
  }
  return { title: withoutOwner || name, fork, generated: false };
};

/** Compact label shown in the chat header trigger button. */
export const headerChatLabel = (
  name: string | undefined,
  ownerName: string,
  now: number = Date.now(),
): string => {
  if (name === undefined) return "Chats";
  const parsed = parseChatName(name, ownerName, now);
  return parsed.fork === null
    ? parsed.title
    : `${parsed.fork.kind} #${parsed.fork.number} · ${parsed.title}`;
};

const emptyPlaceholders = new Set(["[The chat is empty]", "[The message is empty]"]);

/** Returns clean preview text for a chat's last message, or empty string when there is none. */
export const previewText = (lastMessage: string): string => {
  const trimmed = lastMessage.trim();
  if (trimmed === "" || emptyPlaceholders.has(trimmed)) return "";
  return trimmed.replace(/\s+/g, " ");
};

const startOfDay = (ms: number): number => {
  const date = new Date(ms);
  return new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
};

/** Maps a chat's last-message timestamp into a human recency bucket. */
export const timeBucket = (date: Schema.Json, now: number = Date.now()): TimeBucket => {
  const ms = timeOf(date);
  if (Number.isNaN(ms)) return "Earlier";
  const today = startOfDay(now);
  const dayMs = 24 * 60 * 60 * 1000;
  if (ms >= today) return "Today";
  if (ms >= today - dayMs) return "Yesterday";
  if (ms >= today - 7 * dayMs) return "This week";
  if (ms >= today - 30 * dayMs) return "This month";
  return "Earlier";
};

const compareRecency = (a: Chats_Summary, b: Chats_Summary): number => {
  const ta = timeOf(a.last_date);
  const tb = timeOf(b.last_date);
  if (!Number.isNaN(ta) && !Number.isNaN(tb) && tb !== ta) return tb - ta;
  if (!Number.isNaN(tb) && Number.isNaN(ta)) return 1;
  if (!Number.isNaN(ta) && Number.isNaN(tb)) return -1;
  return String(b.last_date).localeCompare(String(a.last_date));
};

/** Filters chats by query (raw name, display title, or last message) and sorts them. */
export const filterAndSortChats = (
  chats: ReadonlyArray<Chats_Summary>,
  ownerName: string,
  query: string,
  sort: ChatSort,
  now: number = Date.now(),
): ReadonlyArray<Chats_Summary> => {
  const term = query.trim().toLowerCase();
  const filtered =
    term === ""
      ? [...chats]
      : chats.filter((chat) => {
          const parsed = parseChatName(chat.name, ownerName, now);
          return (
            chat.name.toLowerCase().includes(term) ||
            parsed.title.toLowerCase().includes(term) ||
            chat.last_message.toLowerCase().includes(term)
          );
        });
  if (sort === "messages") {
    return filtered.sort((a, b) => b.messages - a.messages || compareRecency(a, b));
  }
  if (sort === "name") {
    return filtered.sort((a, b) => {
      const la = parseChatName(a.name, ownerName, now).title;
      const lb = parseChatName(b.name, ownerName, now).title;
      return la.localeCompare(lb, undefined, { sensitivity: "base" }) || compareRecency(a, b);
    });
  }
  return filtered.sort(compareRecency);
};

/** Groups sorted chats into contiguous recency sections while preserving order. */
export const groupByRecency = (
  chats: ReadonlyArray<Chats_Summary>,
  now: number = Date.now(),
): ReadonlyArray<{ readonly bucket: TimeBucket; readonly items: ReadonlyArray<Chats_Summary> }> => {
  const groups: Array<{ readonly bucket: TimeBucket; readonly items: Array<Chats_Summary> }> = [];
  for (const chat of chats) {
    const bucket = timeBucket(chat.last_date, now);
    const last = groups[groups.length - 1];
    if (last !== undefined && last.bucket === bucket) {
      last.items.push(chat);
    } else {
      groups.push({ bucket, items: [chat] });
    }
  }
  return groups;
};
