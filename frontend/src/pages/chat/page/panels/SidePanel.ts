import type { Html } from "@effect/ui/html";
import type { AsyncResult } from "effect/reactivity";
import type { Reply_Prompt } from "../../../../api/generated.ts";
import type { Group } from "../../../../queries/characters/ListGroups.ts";
import type { Character } from "../../../../queries/characters/ReadCharacter.ts";
import type { Owner } from "../../../../queries/chats/Owner.ts";
import type { MediaPolicy } from "../../../../queries/settings/media/ReadExternalMedia.ts";
import { chatWorldOf } from "../../../worlds/ChatWorldPicker.ts";
import { ChatPageMessage } from "../../actions.ts";
import type { ChatPage as Page } from "../../messages/Message.ts";
import { CharacterPanel } from "./CharacterPanel.ts";
import { type Member, MembersPanel } from "./MembersPanel.ts";
import { NotePanel } from "./NotePanel.ts";
import { PromptPanel } from "./PromptPanel.ts";
import { SummaryPanel } from "./SummaryPanel.ts";

/**
 * The column beside the chat: the next prompt while inspecting it, the chat's
 * author's note while writing one, its summary while reading it, else who the chat is with, a character or
 * a group's members.
 */
export const SidePanel = (
  h: Html.H<ChatPageMessage>,
  options: {
    /** The character's card, nothing in a group's chat. */
    readonly card: string | undefined;
    /** Whose chat it is, which the author's note and the summary are written through. */
    readonly owner: Owner;
    readonly chat: string | undefined;
    /** The page the chat is read at, which the note and its revision come from. */
    readonly page: Page | undefined;
    readonly character: Character | undefined;
    readonly group: Group | undefined;
    readonly cast: ReadonlyArray<Member>;
    readonly messages: number;
    readonly inspecting: boolean;
    readonly noting: boolean;
    readonly summarizing: boolean;
    /** Whether the panel stands over the chat, which only a narrow screen needs. */
    readonly about: boolean;
    /** Whether a member can be asked to speak now. */
    readonly ready: boolean;
    readonly prompt: AsyncResult.AsyncResult<Reply_Prompt, string>;
    /** Whether the character's creator notes load media from another origin. */
    readonly media: MediaPolicy;
  },
) => {
  if (options.inspecting)
    return PromptPanel(h, options.prompt, options.messages, ChatPageMessage.ClickedInspect());
  const { chat, page } = options;
  if (options.noting && chat !== undefined && page !== undefined)
    return NotePanel(h, {
      key: "note",
      props: { owner: options.owner, chat, revision: page.revision, note: page.note },
      onEmit: { RequestedClose: () => ChatPageMessage.RequestedCloseNote() },
    });
  if (options.summarizing && chat !== undefined)
    return SummaryPanel(h, {
      key: "summary",
      props: { owner: options.owner, chat },
      onEmit: { RequestedClose: () => ChatPageMessage.ClickedSummary() },
    });
  const chatWorld = chatWorldOf(page?.header);
  if (options.card !== undefined)
    return CharacterPanel(h, {
      card: options.card,
      owner: options.owner,
      chat: options.chat,
      chatWorld,
      character: options.character,
      messages: options.messages,
      open: options.about,
      media: options.media,
    });
  return (
    options.group !== undefined &&
    MembersPanel(h, {
      group: options.group,
      owner: options.owner,
      chat: options.chat,
      chatWorld,
      cast: options.cast,
      messages: options.messages,
      ready: options.ready,
      open: options.about,
    })
  );
};
