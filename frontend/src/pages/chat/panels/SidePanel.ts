import type { Html } from "@effect/ui/html";
import type { AsyncResult } from "effect/reactivity";
import type { Reply_Prompt } from "../../../api/generated.ts";
import type { Character } from "../../../queries/characters/ReadCharacter.ts";
import type { Group } from "../../../queries/groups/ListGroups.ts";
import type { ChatPageMessage } from "../actions.ts";
import { CharacterPanel } from "./CharacterPanel.ts";
import { type Member, MembersPanel } from "./MembersPanel.ts";
import { PromptPanel } from "./PromptPanel.ts";

/**
 * The column beside the chat: the next prompt while inspecting it, else who
 * the chat is with, a character or a group's members.
 */
export const SidePanel = (
  h: Html.H<ChatPageMessage>,
  options: {
    /** The character's card, nothing in a group's chat. */
    readonly card: string | undefined;
    readonly character: Character | undefined;
    readonly group: Group | undefined;
    readonly cast: ReadonlyArray<Member>;
    readonly messages: number;
    readonly inspecting: boolean;
    /** Whether the panel stands over the chat, which only a narrow screen needs. */
    readonly about: boolean;
    /** Whether a member can be asked to speak now. */
    readonly ready: boolean;
    readonly prompt: AsyncResult.AsyncResult<Reply_Prompt, string>;
  },
) => {
  if (options.inspecting) return PromptPanel(h, options.prompt, options.messages);
  if (options.card !== undefined)
    return CharacterPanel(h, {
      card: options.card,
      character: options.character,
      messages: options.messages,
      open: options.about,
    });
  return (
    options.group !== undefined &&
    MembersPanel(h, {
      group: options.group,
      cast: options.cast,
      messages: options.messages,
      ready: options.ready,
      open: options.about,
    })
  );
};
