import type { AskedKind } from "../actions.ts";
import type { Message, ChatPage as Page } from "./Message.ts";

/** The chat's last message on the page, if it has one. */
export const lastOf = (page: Page) => page.messages[page.messages.length - 1];

/** A reply from `name` before its first token. */
export const streamedFrom = (name: string): Message => ({
  name,
  is_user: false,
  mes: "",
  send_date: Date.now(),
});

const swipeOf = (message: Message): Message => {
  const swipes = message.swipes ?? [message.mes];
  return { ...message, mes: "", extra: {}, swipes: [...swipes, ""], swipe_id: swipes.length };
};

const continued = ({ extra, ...message }: Message): Message => {
  const { display_text: _shown, ...kept } = extra ?? {};
  return { ...message, extra: kept };
};

/** Where an asked-for reply goes while it streams: over which message, and starting as what. */
export const placed = (kind: AskedKind, page: Page, name: string) => {
  const last = lastOf(page);
  const at = page.total - 1;
  if (last === undefined)
    return kind === "regenerate" ? { at: null, streamed: streamedFrom(name) } : undefined;
  switch (kind) {
    case "regenerate":
      return last.is_user === true
        ? { at: null, streamed: streamedFrom(name) }
        : { at, streamed: streamedFrom(last.name) };
    case "swipe":
      return last.is_user === true ? undefined : { at, streamed: swipeOf(last) };
    case "continue":
      return { at, streamed: continued(last) };
  }
};
