import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { ChatsTag } from "../tags.ts";
import { Group, groupOf } from "./ListGroups.ts";

/** One group, as its file holds it. */
export class ReadGroup extends Query.Service<ReadGroup>()("queries/ReadGroup", {
  args: { group: Schema.String },
  success: Group,
  error: Schema.String,
  staleTime: "10 seconds",
  tags: [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ group }) =>
        taverne.getGroup(group, undefined).pipe(Effect.map(groupOf), withReason);
    }),
  );
}
