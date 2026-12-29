import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Tags_Shown } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { SettingsTag } from "../tags.ts";

/** Every tag SillyTavern keeps, with who carries it, in its sorted order. */
export class ListTags extends Query.Service<ListTags>()("queries/ListTags", {
  success: Schema.Array(Tags_Shown),
  error: Schema.String,
  staleTime: "5 minutes",
  tags: [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return () =>
        taverne.listTags(undefined).pipe(
          Effect.map((tags) =>
            [...tags].sort(
              (a, b) =>
                (a.sort_order ?? Number.MAX_SAFE_INTEGER) -
                  (b.sort_order ?? Number.MAX_SAFE_INTEGER) || a.name.localeCompare(b.name),
            ),
          ),
          withReason,
        );
    }),
  );
}
