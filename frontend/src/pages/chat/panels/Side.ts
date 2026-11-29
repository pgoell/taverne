import type { Html } from "@effect/ui/html";
import type { AsyncResult } from "effect/reactivity";
import type { Reply_Prompt } from "../../../api/generated.ts";
import type { Character } from "../../../queries/characters/ReadCharacter.ts";
import type { Group } from "../../../queries/groups/ListGroups.ts";
import type { ChatPageMessage } from "../actions.ts";
import { CharacterPanel } from "./CharacterPanel.ts";
import { type Member, MembersPanel } from "./MembersPanel.ts";
import { PromptPanel } from "./PromptPanel.ts";

export { castOf, type Member, MemberStrip } from "./MembersPanel.ts";

/** Who the chat is with: its name, the portrait its messages fall back on, and a group's cast. */
export interface Who {
  readonly name: string;
  readonly portrait: string | undefined;
  readonly pictures: ReadonlyArray<string>;
  readonly character: Character | undefined;
  readonly group: Group | undefined;
  readonly cast: ReadonlyArray<Member>;
}

/** What the column shows besides who the chat is with. */
export interface Beside {
  readonly chat: string | undefined;
  readonly prompt: AsyncResult.AsyncResult<Reply_Prompt, string>;
  readonly messages: number;
  readonly ready: boolean;
  readonly inspecting: boolean;
  readonly open: boolean;
}

/** The column beside a chat: the prompt while inspecting it, else the character or the group. */
export const Side = (h: Html.H<ChatPageMessage>, who: Who, beside: Beside) => {
  if (beside.inspecting) return PromptPanel(h, beside.prompt, beside.messages);
  if (who.portrait !== undefined)
    return CharacterPanel(h, {
      card: who.portrait,
      chat: beside.chat,
      character: who.character,
      messages: beside.messages,
      open: beside.open,
    });
  return (
    who.group !== undefined &&
    MembersPanel(h, {
      group: who.group,
      cast: who.cast,
      messages: beside.messages,
      ready: beside.ready,
      open: beside.open,
    })
  );
};
