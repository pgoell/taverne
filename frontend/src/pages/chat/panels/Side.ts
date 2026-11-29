import type { Html } from "@effect/ui/html";
import type { AsyncResult } from "effect/reactivity";
import type { Reply_Prompt } from "../../../api/generated.ts";
import type { Character } from "../../../queries/characters/ReadCharacter.ts";
import { ChatPageMessage } from "../actions.ts";
import type { ChatPage as Page } from "../messages/Message.ts";
import { CharacterPanel } from "./CharacterPanel.ts";
import { NotePanel } from "./NotePanel.ts";
import { PromptPanel } from "./PromptPanel.ts";

/**
 * The right column of the chat view: the prompt the next reply would be sent,
 * the chat's author's note, or the character it is with. The header's toggles
 * pick which, and the character shows when neither is open.
 */
export const Side = (
  h: Html.H<ChatPageMessage>,
  options: {
    readonly card: string;
    readonly chat: string | undefined;
    readonly character: Character | undefined;
    readonly page: Page | undefined;
    readonly prompt: AsyncResult.AsyncResult<Reply_Prompt, string>;
    readonly total: number;
    readonly inspecting: boolean;
    readonly noting: boolean;
  },
) => {
  if (options.inspecting) return PromptPanel(h, options.prompt, options.total);
  const { chat, page } = options;
  if (options.noting && chat !== undefined && page !== undefined) {
    return NotePanel(h, {
      key: "note",
      props: { card: options.card, chat, revision: page.revision, note: page.note },
      onEmit: { RequestedClose: () => ChatPageMessage.RequestedCloseNote() },
    });
  }
  return CharacterPanel(h, {
    card: options.card,
    character: options.character,
    messages: options.total,
  });
};
