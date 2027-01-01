import type { Taverne } from "./taverne.ts";

/** A character card with the fields a test does not care about left empty. */
export const cardOf = (name: string, fields: Readonly<Record<string, unknown>> = {}) => ({
  spec: "chara_card_v2",
  spec_version: "2.0",
  data: {
    name,
    description: `${name} keeps the inn.`,
    personality: "",
    scenario: "",
    first_mes: `Welcome in, I am ${name}.`,
    mes_example: "",
    creator_notes: "",
    system_prompt: "",
    post_history_instructions: "",
    alternate_greetings: [],
    tags: [],
    creator: "",
    character_version: "",
    extensions: {},
    ...fields,
  },
});

/** Makes a character and returns the id its routes go by. */
export const seedCharacter = async (
  taverne: Taverne,
  name: string,
  fields?: Readonly<Record<string, unknown>>,
): Promise<string> => {
  const made = await taverne.api<{ stem: string }>("POST", "/characters", cardOf(name, fields));
  return made.stem;
};

/** Makes a character with one chat, open on its first message, and returns the chat's page. */
export const seedChat = async (
  taverne: Taverne,
  name: string,
  fields?: Readonly<Record<string, unknown>>,
): Promise<string> => {
  const card = await seedCharacter(taverne, name, fields);
  const chat = await taverne.api<{ name: string }>("POST", `/characters/${card}/chats`, {});
  return `/chat/${card}?chat=${encodeURIComponent(chat.name)}`;
};
