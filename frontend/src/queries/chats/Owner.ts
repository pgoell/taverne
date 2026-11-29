import { Schema } from "effect";

/** Whose chat it is: one character's, by card stem, or a group's, by group id. */
export const Owner = Schema.Union([
  Schema.Struct({ card: Schema.String }),
  Schema.Struct({ group: Schema.String }),
]);
export type Owner = typeof Owner.Type;

/** Picks the branch of `owner`: a character's chat or a group's. */
export const byOwner = <A>(
  owner: Owner,
  cases: { readonly card: (card: string) => A; readonly group: (group: string) => A },
): A => ("card" in owner ? cases.card(owner.card) : cases.group(owner.group));

/** The stem of a card file, `Ada` for `Ada.png`, which every character route names it by. */
export const stemOf = (file: string): string => file.replace(/\.png$/i, "");
