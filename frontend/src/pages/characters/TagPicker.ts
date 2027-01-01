import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Plus, Tag, X } from "lucide";
import type { Tags_Shown } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { ListTags } from "../../queries/characters/ListTags.ts";
import { CharactersTag, SettingsTag } from "../../queries/tags.ts";

const TagPickerMessage = UiSchema.TaggedEnum({
  UpdatedName: { text: Schema.String },
  SubmittedTag: {},
  ClickedRemove: { id: Schema.String },
  SucceededChangeTags: {},
  FailedChangeTags: { reason: Schema.String },
});
type TagPickerMessage = typeof TagPickerMessage.Type;

const Change = Schema.Union([
  Schema.TaggedStruct("Assign", { id: Schema.String }),
  Schema.TaggedStruct("Create", { name: Schema.String }),
  Schema.TaggedStruct("Unassign", { id: Schema.String }),
]);

class ChangeTags extends Command.Service<ChangeTags>()("characters/ChangeTags", {
  args: { card: Schema.String, change: Change },
  success: TagPickerMessage,
  mode: "queue",
  invalidates: () => [SettingsTag, CharactersTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, change }) => {
        const members = { payload: { characters: [card] } };
        const call =
          change._tag === "Unassign"
            ? withReason(taverne.unassignTag(change.id, members))
            : change._tag === "Assign"
              ? withReason(taverne.assignTag(change.id, members))
              : withReason(taverne.createTag({ payload: { name: change.name } })).pipe(
                  Effect.flatMap((tag) => withReason(taverne.assignTag(tag.id, members))),
                );
        return call.pipe(
          Effect.match({
            onSuccess: () => TagPickerMessage.SucceededChangeTags(),
            onFailure: (reason) => TagPickerMessage.FailedChangeTags({ reason }),
          }),
        );
      };
    }),
  );
}

const TagPickerModel = Schema.Struct({ name: Schema.String, error: Schema.String });
type TagPickerModel = typeof TagPickerModel.Type;

const TagPickerDef = Html.component({
  name: "TagPicker",
  props: Schema.Struct({ card: Schema.String }),
  model: TagPickerModel,
  message: TagPickerMessage,
  queries: { tags: { query: ListTags, args: () => ({}) } },
});

type H = Html.H<TagPickerMessage>;

const style = (tag: Tags_Shown) => ({
  ...(tag.color === "" ? {} : { "background-color": tag.color }),
  ...(tag.color2 === "" ? {} : { color: tag.color2 }),
});

const Chip = (h: H, tag: Tags_Shown) =>
  h.span
    .class(
      cn(
        "inline-flex min-h-8 max-w-full items-center gap-1 rounded-full bg-muted pr-1 pl-2.5 text-xs sm:h-7 sm:min-h-0",
      ),
    )
    .style(style(tag))
    .children(
      h.span.class(cn("truncate")).children(tag.name),
      h.button
        .class(
          cn(
            "flex size-7 shrink-0 items-center justify-center rounded-full opacity-75 hover:bg-black/30 hover:opacity-100 sm:size-5",
          ),
        )
        .attrs({ type: "button", "aria-label": `Remove the tag ${tag.name}`, title: "Remove" })
        .on("click", TagPickerMessage.ClickedRemove({ id: tag.id }))
        .children(Icon(h, X, "size-3")),
    );

const view = TagPickerDef.fragment((h, model: TagPickerModel) => {
  const all = AsyncResult.getOrElse(h.queries.tags, () => []);
  const card = h.props.card;
  const carried = all.filter((tag) => tag.characters.includes(card));
  const listId = `tags-${card}`;
  return h.section
    .class(cn("flex flex-col gap-2 rounded-xl border border-border bg-glass-strong p-3"))
    .children(
      h.p
        .class(cn("flex items-center gap-2 text-sm font-medium"))
        .children(Icon(h, Tag, "size-4 text-muted-foreground"), "Gallery tags"),
      carried.length > 0 &&
        h.div.class(cn("flex flex-wrap gap-1.5")).children(...carried.map((tag) => Chip(h, tag))),
      h.form
        .class(cn("flex items-center gap-1.5"))
        .on("submit", TagPickerMessage.SubmittedTag())
        .children(
          h.input
            .class(
              cn(
                "h-10 min-w-0 flex-1 rounded-md border border-border bg-input px-2.5 text-base outline-none placeholder:text-muted-foreground focus:border-primary/50 sm:h-8 sm:text-sm",
              ),
            )
            .attrs({
              "aria-label": "Add a tag",
              placeholder: "Add a tag…",
              list: listId,
              autocomplete: "off",
            })
            .value(model.name)
            .on("input", ({ value }) => TagPickerMessage.UpdatedName({ text: value })),
          h.button
            .class(
              cn(
                "flex h-10 shrink-0 items-center justify-center gap-1 rounded-md border border-border bg-muted px-3 text-xs font-medium text-foreground transition-colors hover:bg-accent disabled:opacity-40 sm:h-8 sm:px-2.5",
              ),
            )
            .attrs({ type: "submit", "aria-label": "Add tag" })
            .disabled(model.name.trim() === "")
            .children(Icon(h, Plus, "size-3.5"), "Add"),
          h.datalist
            .attr("id", listId)
            .children(
              ...all
                .filter((tag) => !tag.characters.includes(card))
                .map((tag) => h.option.attr("value", tag.name)),
            ),
        ),
      model.error !== "" &&
        h.p.class(cn("text-xs text-destructive")).attr("role", "alert").children(model.error),
    );
});

/** The SillyTavern tags one character carries, which the gallery shows and filters by. */
export const TagPickerNoDeps = TagPickerDef.make({
  init: () => ({ name: "", error: "" }),
  update: {
    UpdatedName: ($, { text }) => $.evolve({ name: text }),
    SubmittedTag: ($) => {
      const name = $.model.name.trim();
      if (name === "") return $.model;
      const all = AsyncResult.getOrElse($.queries.tags, () => []);
      const found = all.find((tag) => tag.name.toLowerCase() === name.toLowerCase());
      if (found?.characters.includes($.props.card) === true) return $.evolve({ name: "" });
      return $.evolve({ name: "", error: "" }).run(
        ChangeTags.make({
          card: $.props.card,
          change: found === undefined ? { _tag: "Create", name } : { _tag: "Assign", id: found.id },
        }),
      );
    },
    ClickedRemove: ($, { id }) =>
      $.evolve({ error: "" }).run(
        ChangeTags.make({ card: $.props.card, change: { _tag: "Unassign", id } }),
      ),
    SucceededChangeTags: ($) => $.evolve({ error: "" }),
    FailedChangeTags: ($, { reason }) => $.evolve({ error: reason }),
  },
  view,
});

export const TagPicker = TagPickerNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ListTags.layer, ChangeTags.layer).pipe(Layer.provide(Taverne.layer())),
  ),
);
