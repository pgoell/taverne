import { Query } from "@effect/ui";
import { Effect, Schema } from "effect";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { SettingsTag } from "../../tags.ts";

export const TemplateKind = Schema.Literals(["instruct", "context", "sysprompt"]);
export type TemplateKind = typeof TemplateKind.Type;

export const TemplateFields = Schema.Record(Schema.String, Schema.Json);
export type TemplateFields = typeof TemplateFields.Type;

/** One text-completion template's stored JSON fields, for previewing in Settings. */
export class ReadTextTemplate extends Query.Service<ReadTextTemplate>()(
  "queries/ReadTextTemplate",
  {
    args: { kind: TemplateKind, name: Schema.String },
    success: TemplateFields,
    error: Schema.String,
    staleTime: "1 minute",
    tags: [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ kind, name }) => withReason(taverne.readTextTemplate(kind, name, undefined));
    }),
  );
}
