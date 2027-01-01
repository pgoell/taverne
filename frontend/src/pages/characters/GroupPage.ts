import { Command, Component, Head, Router, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { ArrowDown, ArrowUp, MessageCircle, Mic, MicOff, Plus, Star, Trash2, X } from "lucide";
import type { Characters_Entry } from "../../api/generated.ts";
import { Groups_Mode, Groups_Strategy } from "../../api/generated.ts";
import { Taverne, thumbnailUrl, withReason } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { pageSurface } from "../../components/ui/glass.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { input, Note, Panel, quietButton, saveButton } from "../../components/ui/Panel.ts";
import { Unsaved } from "../../components/unsaved/Unsaved.ts";
import { ListCharacters } from "../../queries/characters/ListCharacters.ts";
import { fieldsOf, Group, groupOf } from "../../queries/characters/ListGroups.ts";
import { ReadGroup } from "../../queries/characters/ReadGroup.ts";
import { stemOf } from "../../queries/chats/Owner.ts";
import { ChatsTag } from "../../queries/tags.ts";
import { AppRoute, groupChatUrl } from "../../routes.ts";

const GroupMessage = UiSchema.TaggedEnum({
  UpdatedName: { text: Schema.String },
  UpdatedFilter: { text: Schema.String },
  ToggledMember: { file: Schema.String },
  MovedMember: { file: Schema.String, by: Schema.Number },
  ToggledMute: { file: Schema.String },
  PickedStrategy: { strategy: Groups_Strategy },
  PickedMode: { mode: Groups_Mode },
  ToggledSelfResponses: {},
  UpdatedDelay: { text: Schema.String },
  ToggledFavourite: {},
  ClickedSave: {},
  ClickedDiscard: {},
  ClickedDelete: {},
  SucceededSave: {},
  CreatedGroup: { group: Schema.String, chat: Schema.NullOr(Schema.String) },
  DeletedGroup: {},
  FailedChange: { reason: Schema.String },
});
type GroupMessage = typeof GroupMessage.Type;

const failed = (reason: string) => GroupMessage.FailedChange({ reason });

class CreateGroup extends Command.Service<CreateGroup>()("groups/CreateGroup", {
  args: { group: Group },
  success: GroupMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ group }) =>
        withReason(
          taverne.createGroup({
            payload: {
              name: group.name,
              members: group.members,
              disabled_members: group.muted,
              activation_strategy: group.strategy,
              generation_mode: group.mode,
              allow_self_responses: group.selfResponses,
              auto_mode_delay: group.autoDelay,
              fav: group.fav,
            },
          }),
        ).pipe(
          Effect.flatMap((made) => {
            const id = groupOf(made).id;
            return withReason(taverne.startGroupChat(id, undefined)).pipe(
              Effect.map(({ name }) => GroupMessage.CreatedGroup({ group: id, chat: name })),
              Effect.catch(() =>
                Effect.succeed(GroupMessage.CreatedGroup({ group: id, chat: null })),
              ),
            );
          }),
          Effect.catch((reason) => Effect.succeed(failed(reason))),
        );
    }),
  );
}

class SaveGroup extends Command.Service<SaveGroup>()("groups/SaveGroup", {
  args: { group: Group },
  success: GroupMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ group }) =>
        withReason(taverne.saveGroup(group.id, { payload: fieldsOf(group) })).pipe(
          Effect.match({ onSuccess: () => GroupMessage.SucceededSave(), onFailure: failed }),
        );
    }),
  );
}

class DeleteGroup extends Command.Service<DeleteGroup>()("groups/DeleteGroup", {
  args: { group: Schema.String },
  success: GroupMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ group }) =>
        withReason(taverne.deleteGroup(group, undefined)).pipe(
          Effect.match({ onSuccess: () => GroupMessage.DeletedGroup(), onFailure: failed }),
        );
    }),
  );
}

const blank: Group = {
  id: "",
  name: "",
  members: [],
  muted: [],
  strategy: "natural",
  mode: "swap",
  selfResponses: false,
  autoDelay: 5,
  fav: false,
  chat: "",
  lastChat: null,
  fields: {},
};

const GroupModel = Schema.Struct({
  draft: Schema.NullOr(Group),
  filter: Schema.String,
  status: Schema.String,
  error: Schema.String,
  confirmingDelete: Schema.Boolean,
});
type GroupModel = typeof GroupModel.Type;

const GroupDef = Html.component({
  name: "GroupPage",
  props: Schema.Struct({ group: Schema.NullOr(Schema.String) }),
  model: GroupModel,
  message: GroupMessage,
  queries: {
    group: {
      query: ReadGroup,
      args: ({ props }) => (props.group === null ? undefined : { group: props.group }),
    },
    characters: { query: ListCharacters, args: () => ({}) },
  },
});

type H = Html.H<GroupMessage>;

const strategies: ReadonlyArray<readonly [Groups_Strategy, string, string]> = [
  ["natural", "Natural", "Whoever the last message names, then by talkativeness."],
  ["list", "List order", "Every unmuted member answers, top to bottom."],
  ["pooled", "Pooled", "One member who has not spoken since you last did."],
  ["manual", "Manual", "Only the member you pick answers."],
];

const modes: ReadonlyArray<readonly [Groups_Mode, string]> = [
  ["swap", "Only the speaker's card"],
  ["append", "Every member's card"],
  ["append_disabled", "Every member's card, muted ones too"],
];

const iconButton = cn(
  "flex size-9 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:opacity-30 sm:size-8",
);

const nameOf = (characters: ReadonlyArray<Characters_Entry>, file: string) =>
  characters.find((character) => character.stem === stemOf(file))?.name ?? stemOf(file);

const MemberRow = (h: H, group: Group, file: string, at: number, name: string) => {
  const muted = group.muted.includes(file);
  return h.li
    .class(cn("flex items-center gap-2 rounded-lg border border-border bg-black/15 p-2"))
    .children(
      h.img
        .class(
          cn(
            "size-10 shrink-0 rounded-full object-cover object-top",
            muted && "opacity-50 grayscale",
          ),
        )
        .attrs({ src: thumbnailUrl(stemOf(file)), alt: "" }),
      h.span.class(cn("min-w-0 flex-1 truncate font-medium")).children(name),
      h.div.class(cn("ml-auto flex shrink-0 items-center gap-0.5")).children(
        h.button
          .class(iconButton)
          .attrs({ type: "button", "aria-label": `Move ${name} up`, title: "Move up" })
          .disabled(at === 0)
          .on("click", GroupMessage.MovedMember({ file, by: -1 }))
          .children(Icon(h, ArrowUp, "size-4")),
        h.button
          .class(iconButton)
          .attrs({ type: "button", "aria-label": `Move ${name} down`, title: "Move down" })
          .disabled(at === group.members.length - 1)
          .on("click", GroupMessage.MovedMember({ file, by: 1 }))
          .children(Icon(h, ArrowDown, "size-4")),
        h.button
          .class(cn(iconButton, muted && "text-destructive"))
          .attrs({
            type: "button",
            "aria-label": muted ? `Unmute ${name}` : `Mute ${name}`,
            "aria-pressed": String(muted),
            title: muted ? "Muted: never picked to answer" : "Mute",
          })
          .on("click", GroupMessage.ToggledMute({ file }))
          .children(Icon(h, muted ? MicOff : Mic, "size-4")),
        h.button
          .class(cn(iconButton, "hover:text-destructive"))
          .attrs({ type: "button", "aria-label": `Remove ${name}`, title: "Remove" })
          .on("click", GroupMessage.ToggledMember({ file }))
          .children(Icon(h, X, "size-4")),
      ),
    );
};

const Members = (
  h: H,
  group: Group,
  characters: ReadonlyArray<Characters_Entry>,
  filter: string,
) => {
  const term = filter.trim().toLowerCase();
  const addable = characters.filter(
    (character) =>
      !group.members.some((file) => stemOf(file) === character.stem) &&
      (term === "" || character.name.toLowerCase().includes(term)),
  );
  return Panel(h, "Members", "Who is in the group, in the order List order asks them.").children(
    group.members.length === 0
      ? h.p.class(cn("text-sm text-muted-foreground")).children("Add at least one character.")
      : h.ol
          .class(cn("flex flex-col gap-1.5"))
          .children(
            ...group.members.map((file, at) =>
              MemberRow(h, group, file, at, nameOf(characters, file)),
            ),
          ),
    h.input
      .class(input)
      .attrs({ type: "search", placeholder: "Find a character to add…", "aria-label": "Find" })
      .value(filter)
      .on("input", ({ value }) => GroupMessage.UpdatedFilter({ text: value })),
    h.div.class(cn("flex max-h-72 flex-wrap gap-1.5 overflow-y-auto")).children(
      ...addable.map((character) =>
        h.button
          .class(
            cn(
              "flex min-h-9 items-center gap-1.5 rounded-full border border-border bg-black/15 py-1 pr-3 pl-1 text-sm transition-colors hover:border-primary/60 hover:bg-accent",
            ),
          )
          .attrs({ type: "button", "aria-label": `Add ${character.name}` })
          .on("click", GroupMessage.ToggledMember({ file: `${character.stem}.png` }))
          .children(
            h.img
              .class(cn("size-7 shrink-0 rounded-full object-cover object-top"))
              .attrs({ loading: "lazy", src: thumbnailUrl(character.stem), alt: "" }),
            h.span.class(cn("max-w-44 truncate")).children(character.name),
            Icon(h, Plus, "size-3.5 shrink-0 text-muted-foreground"),
          ),
      ),
    ),
  );
};

const Choice = (h: H, options: { label: string; hint: string; on: boolean; click: GroupMessage }) =>
  h.button
    .class(
      cn(
        "flex flex-col items-start gap-0.5 rounded-lg border border-border bg-black/15 px-3 py-2 text-left transition-colors hover:bg-accent",
        options.on && "border-primary/60 bg-primary/15",
      ),
    )
    .attrs({ type: "button", "aria-pressed": String(options.on) })
    .on("click", options.click)
    .children(
      h.span.class(cn("text-sm font-medium")).children(options.label),
      options.hint !== "" &&
        h.span.class(cn("text-xs text-muted-foreground")).children(options.hint),
    );

const Turns = (h: H, group: Group) =>
  Panel(h, "Turns", "Who answers after your message, and what the model reads.").children(
    h.div.class(cn("grid gap-2 sm:grid-cols-2")).children(
      ...strategies.map(([strategy, label, hint]) =>
        Choice(h, {
          label,
          hint,
          on: group.strategy === strategy,
          click: GroupMessage.PickedStrategy({ strategy }),
        }),
      ),
    ),
    h.label.class(cn("flex flex-col gap-1.5")).children(
      h.span.class(cn("text-sm font-medium")).children("Cards in the prompt"),
      h.select
        .class(input)
        .value(group.mode)
        .on("change", ({ value }) =>
          GroupMessage.PickedMode({ mode: Schema.decodeUnknownSync(Groups_Mode)(value) }),
        )
        .children(...modes.map(([mode, label]) => h.option.attr("value", mode).children(label))),
    ),
    h.label.class(cn("flex min-h-9 cursor-pointer items-center gap-2.5 text-sm")).children(
      h.input
        .class(cn("size-4 shrink-0 accent-(--primary)"))
        .attrs({ type: "checkbox" })
        .checked(group.selfResponses)
        .on("change", () => GroupMessage.ToggledSelfResponses()),
      "A member may answer their own message",
    ),
    h.label.class(cn("flex flex-col gap-1.5")).children(
      h.span.class(cn("text-sm font-medium")).children("Auto mode pause, in seconds"),
      h.input
        .class(cn(input, "w-32"))
        .attrs({ type: "number", min: "0", inputmode: "numeric" })
        .value(String(group.autoDelay))
        .on("input", ({ value }) => GroupMessage.UpdatedDelay({ text: value })),
    ),
  );

const Toolbar = (h: H, id: string | null, group: Group | undefined, model: GroupModel) => {
  const dirty = model.draft !== null;
  const ready =
    group !== undefined &&
    group.name.trim() !== "" &&
    (id === null ? group.members.length > 0 : dirty);
  return h.header
    .class(cn("flex h-14 shrink-0 items-center gap-2 border-b border-border px-3 sm:gap-3 sm:px-5"))
    .children(
      h.h1
        .class(cn("min-w-0 truncate font-serif text-lg"))
        .children(id === null ? "New group" : group?.name || "Group"),
      h.span.class(cn("flex-1")),
      dirty &&
        id !== null &&
        h.button
          .class(quietButton)
          .attr("type", "button")
          .on("click", GroupMessage.ClickedDiscard())
          .children("Discard"),
      h.button
        .class(saveButton)
        .attr("type", "button")
        .disabled(!ready)
        .on("click", GroupMessage.ClickedSave())
        .children(id === null ? "Create group" : "Save"),
    );
};

const actionButton = cn(
  quietButton,
  "border border-border bg-black/15 sm:border-0 sm:bg-transparent",
);

const Actions = (h: H, id: string, group: Group, confirmingDelete: boolean) =>
  h.div.class(cn("flex flex-wrap gap-1.5")).children(
    h.a
      .class(actionButton)
      .attr("href", groupChatUrl(id))
      .children(Icon(h, MessageCircle, "size-4"), "Chat"),
    h.button
      .class(cn(actionButton, group.fav && "text-dialogue"))
      .attr("type", "button")
      .on("click", GroupMessage.ToggledFavourite())
      .children(
        Icon(h, Star, cn("size-4", group.fav && "fill-current")),
        group.fav ? "Favourited" : "Favourite",
      ),
    h.button
      .class(
        cn(
          actionButton,
          "hover:text-destructive",
          confirmingDelete && "border-destructive/40 bg-destructive/15 text-destructive",
        ),
      )
      .attr("type", "button")
      .on("click", GroupMessage.ClickedDelete())
      .children(Icon(h, Trash2, "size-4"), confirmingDelete ? "Confirm delete" : "Delete"),
  );

const Form = (
  h: H,
  id: string | null,
  group: Group,
  characters: ReadonlyArray<Characters_Entry>,
  model: GroupModel,
) =>
  h.div.class(cn("flex-1 overflow-y-auto")).children(
    h.div.class(cn("mx-auto flex max-w-3xl flex-col gap-4 p-3 md:p-6")).children(
      Note(h, model.error, "error"),
      Note(h, model.status),
      Panel(h, "Group", "The name the gallery and the chat show.").children(
        h.input
          .class(input)
          .attrs({ "aria-label": "Name", placeholder: "The adventuring party" })
          .value(group.name)
          .on("input", ({ value }) => GroupMessage.UpdatedName({ text: value })),
        id !== null && Actions(h, id, group, model.confirmingDelete),
      ),
      Members(h, group, characters, model.filter),
      Turns(h, group),
    ),
  );

const view = GroupDef.fragment((h, model: GroupModel) => {
  const id = h.props.group;
  const read = AsyncResult.getOrElse(h.queries.group, () => undefined);
  const group = model.draft ?? read ?? (id === null ? blank : undefined);
  const characters = AsyncResult.getOrElse(h.queries.characters, () => []);
  return h.main
    .class(cn(pageSurface, "flex min-w-0 flex-1 flex-col overflow-hidden"))
    .children(
      Toolbar(h, id, group, model),
      AsyncResult.isFailure(h.queries.group)
        ? h.p
            .class(cn("m-auto text-destructive"))
            .attr("role", "alert")
            .children("This group could not be read.")
        : group === undefined
          ? h.p.class(cn("m-auto text-muted-foreground")).children("Loading…")
          : Form(h, id, group, characters, model),
      Unsaved(h, { props: { dirty: model.draft !== null } }),
    );
});

const openPage = (route: AppRoute) => Router.push(AppRoute, route).pipe(Command.asNoop);

type State = {
  readonly props: { readonly group: string | null };
  readonly model: GroupModel;
  readonly queries: { readonly group: AsyncResult.AsyncResult<Group, string> };
};

const current = ($: State): Group | undefined =>
  $.model.draft ??
  AsyncResult.getOrElse($.queries.group, () => undefined) ??
  ($.props.group === null ? blank : undefined);

const edit = ($: State, change: (group: Group) => Group) => {
  const group = current($);
  return group === undefined ? $.model : { ...$.model, draft: change(group), status: "" };
};

const toggled = (list: ReadonlyArray<string>, item: string) =>
  list.includes(item) ? list.filter((other) => other !== item) : [...list, item];

const moved = (list: ReadonlyArray<string>, item: string, by: number) => {
  const from = list.indexOf(item);
  const to = from + by;
  if (from < 0 || to < 0 || to >= list.length) return list;
  const next = [...list];
  next.splice(from, 1);
  next.splice(to, 0, item);
  return next;
};

/** The editor for one group, or for a new one when `group` is null. */
export const GroupPageNoDeps = GroupDef.make({
  init: () => ({ draft: null, filter: "", status: "", error: "", confirmingDelete: false }),
  update: {
    UpdatedName: ($, { text }) => edit($, (group) => ({ ...group, name: text })),
    UpdatedFilter: ($, { text }) => $.evolve({ filter: text }),
    ToggledMember: ($, { file }) =>
      edit($, (group) => ({
        ...group,
        members: toggled(group.members, file),
        muted: group.muted.filter((other) => other !== file),
      })),
    MovedMember: ($, { file, by }) =>
      edit($, (group) => ({ ...group, members: moved(group.members, file, by) })),
    ToggledMute: ($, { file }) =>
      edit($, (group) => ({ ...group, muted: toggled(group.muted, file) })),
    PickedStrategy: ($, { strategy }) => edit($, (group) => ({ ...group, strategy })),
    PickedMode: ($, { mode }) => edit($, (group) => ({ ...group, mode })),
    ToggledSelfResponses: ($) =>
      edit($, (group) => ({ ...group, selfResponses: !group.selfResponses })),
    UpdatedDelay: ($, { text }) =>
      edit($, (group) => ({ ...group, autoDelay: Math.max(0, Math.round(Number(text) || 0)) })),
    ToggledFavourite: ($) => edit($, (group) => ({ ...group, fav: !group.fav })),
    ClickedSave: ($) => {
      const group = current($);
      if (group === undefined) return $.model;
      const step = $.evolve({ status: "", error: "" });
      return $.props.group === null
        ? step.run(CreateGroup.make({ group }))
        : step.run(SaveGroup.make({ group }));
    },
    ClickedDiscard: ($) =>
      $.evolve({ draft: null, status: "", error: "", confirmingDelete: false }),
    ClickedDelete: ($) => {
      const id = $.props.group;
      if (id === null) return $.model;
      return $.model.confirmingDelete
        ? $.evolve({ confirmingDelete: false }).run(DeleteGroup.make({ group: id }))
        : $.evolve({ confirmingDelete: true });
    },
    SucceededSave: ($) => $.evolve({ draft: null, status: "Saved.", error: "" }),
    CreatedGroup: ($, { group, chat }) =>
      $.evolve({ draft: null }).run(
        openPage(AppRoute.GroupChat({ params: { group }, search: chat === null ? {} : { chat } })),
      ),
    DeletedGroup: ($) => $.run(openPage(AppRoute.Home())),
    FailedChange: ($, { reason }) => $.evolve({ error: reason, status: "" }),
  },
  head: ({ props }) => [Head.title(props.group === null ? "New group" : "Group")],
  view,
});

export const GroupPage = GroupPageNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ReadGroup.layer,
      ListCharacters.layer,
      CreateGroup.layer,
      SaveGroup.layer,
      DeleteGroup.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
