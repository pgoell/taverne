import type { Characters_Entry } from "../../api/generated.ts";
import type { Character } from "../../queries/characters/ReadCharacter.ts";
import { byOwner, type Owner } from "../../queries/chats/Owner.ts";
import type { Group } from "../../queries/groups/ListGroups.ts";
import { castOf, type Member } from "./MembersPanel.ts";

/** Who the chat is with: its name, the portrait its messages fall back on, and a group's cast. */
export interface Who {
  readonly name: string;
  readonly portrait: string | undefined;
  readonly pictures: ReadonlyArray<string>;
  readonly character: Character | undefined;
  readonly group: Group | undefined;
  readonly cast: ReadonlyArray<Member>;
}

/** Who the chat `owner` names is with, from the card or group and the characters read for it. */
export const whoOf = (
  owner: Owner,
  character: Character | undefined,
  group: Group | undefined,
  characters: ReadonlyArray<Characters_Entry>,
): Who => {
  const cast = castOf(group, characters);
  return byOwner<Who>(owner, {
    card: (card) => ({
      name: character?.name ?? card,
      portrait: card,
      pictures: [card],
      character,
      group: undefined,
      cast,
    }),
    group: (id) => ({
      name: group?.name ?? id,
      portrait: undefined,
      pictures: cast.map((member) => member.card),
      character: undefined,
      group,
      cast,
    }),
  });
};
