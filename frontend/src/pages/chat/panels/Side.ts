import type { Html } from "@effect/ui/html";
import { AsyncResult } from "effect/reactivity";
import type { Characters_Entry, Reply_Prompt } from "../../../api/generated.ts";
import { cn } from "../../../components/ui/cn.ts";
import type { Character } from "../../../queries/characters/ReadCharacter.ts";
import { byOwner, type Owner } from "../../../queries/chats/Owner.ts";
import type { Group } from "../../../queries/groups/ListGroups.ts";
import type { ChatPageMessage } from "../actions.ts";
import { NoChats } from "../ChatFrame.ts";
import type { Controls, Shown } from "../messages/Controls.ts";
import { MessageList } from "../messages/MessageView.ts";
import { CharacterPanel } from "./CharacterPanel.ts";
import { castOf, type Member, MembersPanel } from "./MembersPanel.ts";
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

/** Who the chat is with, from the character or the group it belongs to. */
export const whoOf = (
  owner: Owner,
  found: {
    readonly character: Character | undefined;
    readonly group: Group | undefined;
    readonly characters: ReadonlyArray<Characters_Entry>;
  },
): Who => {
  const cast = castOf(found.group, found.characters);
  return byOwner<Who>(owner, {
    card: (card) => ({
      name: found.character?.name ?? card,
      portrait: card,
      pictures: [card],
      character: found.character,
      group: undefined,
      cast,
    }),
    group: (id) => ({
      name: found.group?.name ?? id,
      portrait: undefined,
      pictures: cast.map((member) => member.card),
      character: undefined,
      group: found.group,
      cast,
    }),
  });
};

/** The messages of the open chat, or what stands in their place. */
export const Body = (
  h: Html.H<ChatPageMessage>,
  read: {
    readonly page: AsyncResult.AsyncResult<unknown, unknown>;
    readonly chats: AsyncResult.AsyncResult<unknown, unknown>;
  },
  options: {
    readonly chat: string | undefined;
    readonly shown: ReadonlyArray<Shown>;
    readonly portrait: string | undefined;
    readonly controls: Controls;
  },
) => {
  if (AsyncResult.isFailure(read.page) || AsyncResult.isFailure(read.chats))
    return h.p
      .class(cn("m-auto text-destructive"))
      .attr("role", "alert")
      .children("This chat could not be read.");
  if (AsyncResult.isSuccess(read.chats) && options.chat === undefined) return NoChats(h);
  return MessageList(h, options.shown, options.portrait, options.controls);
};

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
