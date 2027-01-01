import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { NotebookPen, X } from "lucide";
import { Taverne, withReason } from "../../../../../api/Taverne.ts";
import { cn } from "../../../../../components/ui/cn.ts";
import { sideSheet } from "../../../../../components/ui/glass.ts";
import { Icon } from "../../../../../components/ui/Icon.ts";
import { closeOnEscape } from "../../../../../components/ui/Panel.ts";
import { byOwner, Owner } from "../../../../../queries/chats/Owner.ts";
import { ChatsTag } from "../../../../../queries/tags.ts";
import { Note } from "../../../messages/Message.ts";

/** The four numbers of a note, which one message carries a new value for. */
const NoteNumber = Schema.Literals(["interval", "position", "depth", "role"]);
export type NoteNumber = typeof NoteNumber.Type;

export const NotePanelMessage = UiSchema.TaggedEnum({
  UpdatedPrompt: { text: Schema.String },
  UpdatedNumber: { field: NoteNumber, value: Schema.Number },
  ClickedSave: {},
  ClickedDiscard: {},
  ClickedClose: {},
  SucceededSave: {},
  FailedSave: { reason: Schema.String },
});
export type NotePanelMessage = typeof NotePanelMessage.Type;

export const NotePanelEvents = UiSchema.TaggedEnum({ RequestedClose: {} });

export class SaveNote extends Command.Service<SaveNote>()("chat/SaveNote", {
  args: {
    owner: Owner,
    chat: Schema.String,
    revision: Schema.String,
    prompt: Schema.String,
    interval: Schema.Number,
    position: Schema.Number,
    depth: Schema.Number,
    role: Schema.Number,
  },
  success: NotePanelMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, ...payload }) =>
        withReason(
          byOwner<Effect.Effect<unknown, unknown>>(owner, {
            card: (card) => taverne.setChatNote(card, chat, { payload }),
            group: (group) => taverne.setGroupChatNote(group, chat, { payload }),
          }),
        ).pipe(
          Effect.match({
            onSuccess: () => NotePanelMessage.SucceededSave(),
            onFailure: (reason) => NotePanelMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

/**
 * `note_position`, the `extension_prompt_types` of SillyTavern's
 * `public/script.js`, in the order `authors-note.js` offers them.
 */
const positions: ReadonlyArray<{ readonly value: number; readonly label: string }> = [
  { value: 0, label: "After the main prompt" },
  { value: 1, label: "In the chat, at a depth" },
  { value: 2, label: "Before the main prompt" },
  { value: -1, label: "Nowhere" },
];

/** `note_role`, the `extension_prompt_roles` of SillyTavern's `public/script.js`. */
const roles: ReadonlyArray<{ readonly value: number; readonly label: string }> = [
  { value: 0, label: "System" },
  { value: 1, label: "User" },
  { value: 2, label: "Assistant" },
];

/** Where the note goes in the chat rather than around the main prompt. */
const IN_CHAT = 1;

const labelOf = (
  among: ReadonlyArray<{ readonly value: number; readonly label: string }>,
  value: number,
) => among.find((one) => one.value === value)?.label;

/** `note` with `field` set to `value`, named field by field so no key widens. */
export const withNumber = (note: Note, field: NoteNumber, value: number): Note => ({
  prompt: note.prompt,
  interval: field === "interval" ? value : note.interval,
  position: field === "position" ? value : note.position,
  depth: field === "depth" ? value : note.depth,
  role: field === "role" ? value : note.role,
});

/** What the note now in the panel would do to the next reply, in words. */
export const summary = (note: Note): string => {
  if (note.prompt.trim() === "") return "The note is empty, so nothing goes in.";
  if (note.interval <= 0) return "A frequency of 0 keeps the note out of every prompt.";
  const every =
    note.interval === 1 ? "every message you send" : `every ${note.interval} messages you send`;
  const where =
    note.position === IN_CHAT
      ? `${note.depth} ${note.depth === 1 ? "message" : "messages"} from the end, as ${(
          labelOf(roles, note.role) ?? `role ${note.role}`
        ).toLowerCase()}`
      : (labelOf(positions, note.position) ?? `position ${note.position}`).toLowerCase();
  return `It goes in ${every}, ${where}.`;
};

const NoteDraft = Schema.Struct({
  note: Note,
  chat: Schema.String,
  revision: Schema.String,
  /** Whether the last save of this draft failed. */
  refused: Schema.Boolean,
});

const NotePanelModel = Schema.Struct({
  /** The note being written, pinned to the chat and revision editing started from. */
  draft: Schema.NullOr(NoteDraft),
  status: Schema.String,
  error: Schema.String,
});
type NotePanelModel = typeof NotePanelModel.Type;

const MOVED = "The chat has changed since you began this note. Save again to keep yours.";

const activeDraft = (model: NotePanelModel, chat: string) =>
  model.draft !== null && model.draft.chat === chat ? model.draft : null;

const NotePanelProps = Schema.Struct({
  owner: Owner,
  chat: Schema.String,
  revision: Schema.String,
  note: Note,
});
type NotePanelProps = typeof NotePanelProps.Type;

const NotePanelDef = Html.component({
  name: "NotePanel",
  props: NotePanelProps,
  model: NotePanelModel,
  message: NotePanelMessage,
  events: NotePanelEvents,
});

/** The draft after `change`, started from the chat's own note when none is open. */
const redrafted = (
  { model, props }: { readonly model: NotePanelModel; readonly props: NotePanelProps },
  change: (note: Note) => Note,
) => {
  const draft = activeDraft(model, props.chat) ?? {
    note: props.note,
    chat: props.chat,
    revision: props.revision,
    refused: false,
  };
  return { ...draft, note: change(draft.note) };
};

type H = Html.H<NotePanelMessage>;

const field = cn(
  "w-full rounded-md border border-border bg-input px-3 py-2 text-base outline-none placeholder:text-muted-foreground focus:border-primary/50 sm:text-sm",
);

/** One labelled control, with the line under it that says what it is for. */
const Field = (h: H, label: string, hint: string) =>
  h.label
    .class(cn("flex flex-col gap-1.5"))
    .children(
      h.span.class(cn("text-sm font-medium")).children(label),
      h.span.class(cn("order-last text-xs text-muted-foreground")).children(hint),
    );

/** A select over one of the note's numbered choices. */
const Choice = (
  h: H,
  options: {
    readonly label: string;
    readonly hint: string;
    readonly field: NoteNumber;
    readonly value: number;
    readonly among: ReadonlyArray<{ readonly value: number; readonly label: string }>;
  },
) =>
  Field(h, options.label, options.hint).children(
    h.select
      .class(cn(field))
      .attr("aria-label", options.label)
      .value(String(options.value))
      .on("change", ({ value }) =>
        NotePanelMessage.UpdatedNumber({ field: options.field, value: Number(value) }),
      )
      .children(
        labelOf(options.among, options.value) === undefined &&
          h.option.attr("value", String(options.value)).children(`Kept as ${options.value}`),
        ...options.among.map((one) =>
          h.option.attr("value", String(one.value)).children(one.label),
        ),
      ),
  );

/** A whole-number box for one of the note's counts. */
const Count = (
  h: H,
  options: {
    readonly label: string;
    readonly hint: string;
    readonly field: NoteNumber;
    readonly value: number;
  },
) =>
  Field(h, options.label, options.hint).children(
    h.input
      .class(cn(field, "tabular-nums"))
      .attrs({ type: "number", min: "0", step: "1", inputmode: "numeric" })
      .value(String(options.value))
      .on("input", ({ value }) =>
        NotePanelMessage.UpdatedNumber({
          field: options.field,
          value: Number.isFinite(Number(value)) ? Math.trunc(Number(value)) : 0,
        }),
      ),
  );

const view = NotePanelDef.fragment((h, model: NotePanelModel) => {
  const draft = activeDraft(model, h.props.chat);
  const note = draft?.note ?? h.props.note;
  const dirty = draft !== null;
  const moved = draft?.refused === true && draft.revision !== h.props.revision;
  return h.aside
    .class(sideSheet("sm:w-[26rem] lg:w-[26rem]"))
    .attr("aria-label", "Author's note")
    .children(
      h.header
        .class(cn("flex h-14 shrink-0 items-center gap-2 border-b border-border px-4"))
        .children(
          Icon(h, NotebookPen, "size-4 shrink-0 text-muted-foreground"),
          h.h2.class(cn("truncate font-serif text-lg")).children("Author's note"),
          h.span
            .class(cn("hidden text-xs text-muted-foreground sm:inline"))
            .children("this chat only"),
          h.button
            .class(
              cn(
                "ml-auto flex size-10 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-8",
              ),
            )
            .attrs({ type: "button", "aria-label": "Close author's note" })
            .on("click", NotePanelMessage.ClickedClose())
            .children(Icon(h, X, "size-4")),
        ),
      h.div.class(cn("flex flex-1 flex-col gap-4 overflow-y-auto p-4")).children(
        Field(h, "Note", "Macros such as {{char}} resolve as the prompt is built.").children(
          h.textarea
            .class(cn(field, "min-h-24 resize-y leading-6 md:min-h-32"))
            .attrs({ rows: "4", placeholder: "Keep the scene in the rain…" })
            .value(note.prompt)
            .on("input", ({ value }) => NotePanelMessage.UpdatedPrompt({ text: value })),
        ),
        Count(h, {
          label: "Frequency",
          hint: "Messages you send between one note and the next. 1 every turn, 0 off.",
          field: "interval",
          value: note.interval,
        }),
        Choice(h, {
          label: "Position",
          hint: "Where in the prompt the note goes.",
          field: "position",
          value: note.position,
          among: positions,
        }),
        note.position === IN_CHAT &&
          Count(h, {
            label: "Depth",
            hint: "How many messages from the end of the chat it sits.",
            field: "depth",
            value: note.depth,
          }),
        note.position === IN_CHAT &&
          Choice(h, {
            label: "Role",
            hint: "Whose turn the note goes in as.",
            field: "role",
            value: note.role,
            among: roles,
          }),
        h.p
          .class(cn("rounded-md bg-muted px-3 py-2 text-xs text-muted-foreground"))
          .children(summary(note)),
      ),
      h.footer
        .class(
          cn(
            "flex shrink-0 flex-wrap items-center justify-end gap-2 border-t border-border px-4 py-3",
          ),
        )
        .children(
          model.error !== "" &&
            h.span
              .class(cn("mr-auto text-sm text-destructive"))
              .attr("role", "alert")
              .children(moved ? `${model.error} ${MOVED}` : model.error),
          model.error === "" &&
            model.status !== "" &&
            h.span
              .class(cn("mr-auto text-sm text-muted-foreground"))
              .attr("role", "status")
              .children(model.status),
          h.button
            .class(
              cn(
                "inline-flex h-9 items-center gap-2 rounded-md px-3 text-sm text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:opacity-40",
              ),
            )
            .attr("type", "button")
            .disabled(!dirty)
            .on("click", NotePanelMessage.ClickedDiscard())
            .children("Discard"),
          h.button
            .class(
              cn(
                "inline-flex h-9 shrink-0 items-center gap-2 rounded-md bg-primary px-4 text-sm font-semibold whitespace-nowrap text-primary-foreground transition-colors hover:bg-primary/90 disabled:opacity-40",
              ),
            )
            .attr("type", "button")
            .disabled(!dirty)
            .on("click", NotePanelMessage.ClickedSave())
            .children("Save note"),
        ),
    );
});

export const NotePanelNoDeps = NotePanelDef.make({
  init: () => ({ draft: null, status: "", error: "" }),
  subscriptions: ({ model, props }) =>
    closeOnEscape(activeDraft(model, props.chat) === null, NotePanelMessage.ClickedClose()),
  update: {
    UpdatedPrompt: ($, { text }) =>
      $.evolve({ draft: redrafted($, (note) => ({ ...note, prompt: text })), status: "" }),
    UpdatedNumber: ($, { field: name, value }) =>
      $.evolve({ draft: redrafted($, (note) => withNumber(note, name, value)), status: "" }),
    ClickedDiscard: ($) => $.evolve({ draft: null, status: "", error: "" }),
    ClickedClose: ($) => $.emit(NotePanelEvents.RequestedClose()),
    ClickedSave: ($) => {
      const draft = $.model.draft;
      if (draft === null) return $.model;
      if (draft.chat !== $.props.chat) {
        return $.evolve({ draft: null, status: "", error: "" });
      }
      const revision = draft.refused ? $.props.revision : draft.revision;
      return $.evolve({
        draft: { ...draft, revision, refused: false },
        status: "Saving…",
        error: "",
      }).run(
        SaveNote.make({
          owner: $.props.owner,
          chat: draft.chat,
          revision,
          ...draft.note,
        }),
      );
    },
    SucceededSave: ($) => $.evolve({ draft: null, status: "Saved.", error: "" }),
    FailedSave: ($, { reason }) =>
      $.evolve({
        draft: (draft) => (draft === null ? null : { ...draft, refused: true }),
        status: "",
        error: reason,
      }),
  },
  view,
});

/**
 * The right column for the chat's author's note: the text, how often it goes
 * in, and where. A save writes SillyTavern's own `chat_metadata` keys at the
 * revision the chat was read at, so a change made against a stale read is
 * refused rather than silently overwriting another writer's note. Saving
 * again after a refusal goes out at the revision the chat has by then.
 */
export const NotePanel = NotePanelNoDeps.pipe(
  Component.provide(SaveNote.layer.pipe(Layer.provide(Taverne.layer()))),
);
