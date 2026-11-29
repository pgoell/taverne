import type { Html } from "@effect/ui/html";
import type { AsyncResult } from "effect/reactivity";
import type { Reply_Prompt } from "../../../api/generated.ts";
import type { Character } from "../../../queries/characters/ReadCharacter.ts";
import type { ChatPageMessage } from "../actions.ts";
import { CharacterPanel } from "./CharacterPanel.ts";
import { PromptPanel } from "./PromptPanel.ts";

/** The column beside the chat: the next prompt while inspecting it, else the character. */
export const SidePanel = (
  h: Html.H<ChatPageMessage>,
  options: {
    readonly card: string;
    readonly character: Character | undefined;
    readonly messages: number;
    readonly inspecting: boolean;
    /** Whether the character shows over the chat, which only a narrow screen needs. */
    readonly about: boolean;
    readonly prompt: AsyncResult.AsyncResult<Reply_Prompt, string>;
  },
) =>
  options.inspecting
    ? PromptPanel(h, options.prompt, options.messages)
    : CharacterPanel(h, {
        card: options.card,
        character: options.character,
        messages: options.messages,
        open: options.about,
      });
