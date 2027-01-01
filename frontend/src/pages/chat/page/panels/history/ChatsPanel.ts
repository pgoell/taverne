import { Component } from "@effect/ui";
import { Html, HtmlSubscription } from "@effect/ui/html";
import { Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { MessagesSquare, Plus, Search, SlidersHorizontal, X } from "lucide";
import { type Chats_Found, Chats_Summary } from "../../../../../api/generated.ts";
import { Taverne } from "../../../../../api/Taverne.ts";
import { cn } from "../../../../../components/ui/cn.ts";
import { glass } from "../../../../../components/ui/glass.ts";
import { Icon } from "../../../../../components/ui/Icon.ts";
import { Owner } from "../../../../../queries/chats/Owner.ts";
import {
  ChatsPanelEvents,
  ChatsPanelMessage,
  DeleteListedChat,
  RenameListedChat,
  SearchOwnerChats,
  SortSchema,
  StartChat,
} from "./actions.ts";
import {
  ChatCard,
  DeleteConfirmRow,
  MessageMatchRow,
  NewChatDrawer,
  RenameRow,
} from "./ChatRow.ts";
import { type ChatSort, filterAndSortChats, groupByRecency, parseChatName } from "./format.ts";

const Working = Schema.Literals(["idle", "creating", "renaming", "deleting"]);

const ChatsPanelModel = Schema.Struct({
  query: Schema.String,
  sort: SortSchema,
  newOptions: Schema.Boolean,
  newName: Schema.String,
  greeting: Schema.Number,
  renaming: Schema.NullOr(Schema.Struct({ chat: Schema.String, draft: Schema.String })),
  deleting: Schema.NullOr(Schema.String),
  working: Working,
  error: Schema.String,
});
type ChatsPanelModel = typeof ChatsPanelModel.Type;

const ChatsPanelProps = Schema.Struct({
  owner: Owner,
  ownerName: Schema.String,
  activeChat: Schema.NullOr(Schema.String),
  activeRevision: Schema.NullOr(Schema.String),
  chats: Schema.Array(Chats_Summary),
  greetings: Schema.Array(Schema.String),
  busy: Schema.Boolean,
});

const ChatsPanelDef = Html.component({
  name: "ChatsPanel",
  props: ChatsPanelProps,
  model: ChatsPanelModel,
  message: ChatsPanelMessage,
  events: ChatsPanelEvents,
  queries: {
    hits: {
      query: SearchOwnerChats,
      debounce: "250 millis",
      args: ({ props, model }) =>
        model.query.trim().length < 2 ? undefined : { owner: props.owner, q: model.query.trim() },
    },
  },
});

type H = Html.H<ChatsPanelMessage>;

const sortOptions: ReadonlyArray<{ readonly id: ChatSort; readonly label: string }> = [
  { id: "recent", label: "Recent" },
  { id: "messages", label: "Longest" },
  { id: "name", label: "Name" },
];

const renderChatItem = (
  h: H,
  chat: Chats_Summary,
  model: ChatsPanelModel,
  props: typeof ChatsPanelProps.Type,
) => {
  const active = chat.name === props.activeChat;
  const rowBusy = model.working !== "idle" || (active && props.busy);
  if (model.renaming?.chat === chat.name) {
    return RenameRow(h, {
      value: model.renaming.draft,
      saving: model.working === "renaming",
      onInput: (text) => ChatsPanelMessage.UpdatedRename({ text }),
      onSubmit: ChatsPanelMessage.SubmittedRename(),
      onCancel: ChatsPanelMessage.CancelledRename(),
    });
  }
  if (model.deleting === chat.name) {
    return DeleteConfirmRow(h, {
      title: parseChatName(chat.name, props.ownerName).title,
      deleting: model.working === "deleting",
      onConfirm: ChatsPanelMessage.ConfirmedDelete(),
      onCancel: ChatsPanelMessage.CancelledDelete(),
    });
  }
  return ChatCard(h, {
    chat,
    ownerName: props.ownerName,
    active,
    disabled: rowBusy,
    onPick: ChatsPanelMessage.ClickedChat({ chat: chat.name }),
    onRename: ChatsPanelMessage.ClickedRename({ chat: chat.name }),
    onDelete: ChatsPanelMessage.ClickedDelete({ chat: chat.name }),
  });
};

const Controls = (h: H, model: ChatsPanelModel, count: number) =>
  h.div.class(cn("flex flex-col gap-2 border-b border-border px-3 py-2.5")).children(
    h.div.class(cn("relative")).children(
      h.span
        .class(
          cn(
            "pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-muted-foreground",
          ),
        )
        .children(Icon(h, Search, "size-3.5")),
      h.input
        .class(
          cn(
            "h-10 w-full rounded-md border border-border bg-input pr-9 pl-8 text-base outline-none placeholder:text-muted-foreground/70 focus:border-primary/50 sm:h-8 sm:pr-7 sm:text-xs",
          ),
        )
        .attrs({
          type: "search",
          enterkeyhint: "search",
          "aria-label": "Filter chats or search messages",
          placeholder: "Filter chats or search messages…",
        })
        .value(model.query)
        .on("input", ({ value }) => ChatsPanelMessage.UpdatedQuery({ text: value })),
      model.query !== "" &&
        h.button
          .class(
            cn(
              "absolute top-1/2 right-1 flex size-8 -translate-y-1/2 items-center justify-center rounded text-muted-foreground hover:bg-accent hover:text-foreground sm:right-1.5 sm:size-5",
            ),
          )
          .attrs({ type: "button", "aria-label": "Clear filter" })
          .on("click", ChatsPanelMessage.UpdatedQuery({ text: "" }))
          .children(Icon(h, X, "size-3.5 sm:size-3")),
    ),
    count > 1 &&
      h.div
        .class(cn("flex items-center gap-1"))
        .attr("role", "group")
        .attr("aria-label", "Sort chats")
        .children(
          ...sortOptions.map((option) => {
            const active = model.sort === option.id;
            return h.button
              .class(
                cn(
                  "min-h-8 rounded-md px-3 py-1.5 text-xs font-medium transition-colors sm:min-h-0 sm:px-2 sm:py-1 sm:text-[11px]",
                  active
                    ? "bg-primary/20 text-foreground"
                    : "text-muted-foreground hover:bg-accent hover:text-foreground",
                ),
              )
              .attrs({ type: "button", "aria-pressed": active ? "true" : "false" })
              .on("click", ChatsPanelMessage.PickedSort({ sort: option.id }))
              .children(option.label);
          }),
        ),
  );

const ChatsBody = (
  h: H,
  model: ChatsPanelModel,
  props: typeof ChatsPanelProps.Type,
  shown: ReadonlyArray<Chats_Summary>,
  hits: ReadonlyArray<Chats_Found>,
  searching: boolean,
) => {
  const term = model.query.trim();
  const grouped = model.sort === "recent" && term === "";
  return h.div.class(cn("flex flex-1 flex-col gap-2 overflow-y-auto p-3")).children(
    model.error !== "" &&
      h.p
        .class(cn("rounded-md bg-destructive/15 px-3 py-2 text-xs text-destructive"))
        .attr("role", "alert")
        .children(model.error),
    shown.length === 0 &&
      !searching &&
      h.p
        .class(cn("py-8 text-center text-xs text-muted-foreground"))
        .children(props.chats.length === 0 ? "No chats yet." : "No chats match that filter."),
    ...(grouped
      ? groupByRecency(shown).flatMap((group) => [
          h.h3
            .class(
              cn(
                "px-1 pt-1.5 text-[11px] font-semibold tracking-wide text-muted-foreground uppercase first:pt-0",
              ),
            )
            .children(group.bucket),
          ...group.items.map((chat) => renderChatItem(h, chat, model, props)),
        ])
      : shown.map((chat) => renderChatItem(h, chat, model, props))),
    searching &&
      hits.length > 0 &&
      h.div.class(cn("mt-2 flex flex-col gap-1.5 border-t border-border pt-3")).children(
        h.h3
          .class(cn("px-1 text-[11px] font-semibold tracking-wide text-muted-foreground uppercase"))
          .children(`In messages (${hits.length})`),
        ...hits.map((hit) =>
          MessageMatchRow(h, {
            hit,
            ownerName: props.ownerName,
            term,
            onPick: ChatsPanelMessage.ClickedHit({ chat: hit.chat, message: hit.message }),
          }),
        ),
      ),
    searching &&
      shown.length === 0 &&
      hits.length === 0 &&
      h.p
        .class(cn("py-8 text-center text-xs text-muted-foreground"))
        .children("No matching chats or messages."),
  );
};

const view = ChatsPanelDef.fragment((h, model: ChatsPanelModel) => {
  const canCustomize = "card" in h.props.owner;
  const shown = filterAndSortChats(h.props.chats, h.props.ownerName, model.query, model.sort);
  const searching = model.query.trim().length >= 2;
  const hits = searching ? AsyncResult.getOrElse(h.queries.hits, () => []) : [];
  return h.aside
    .class(
      cn(
        glass,
        "fixed inset-0 z-30 flex flex-col overflow-hidden max-lg:bg-background max-sm:rounded-none max-sm:border-0 max-sm:pt-[env(safe-area-inset-top)] max-sm:pb-[env(safe-area-inset-bottom)] sm:inset-2 sm:left-auto sm:w-[24rem] lg:static lg:inset-auto lg:w-[24rem] lg:shrink-0",
      ),
    )
    .attr("aria-label", "Chats")
    .children(
      h.header
        .class(cn("flex h-14 shrink-0 items-center gap-2 border-b border-border px-3.5"))
        .children(
          Icon(h, MessagesSquare, "size-4 shrink-0 text-muted-foreground"),
          h.h2.class(cn("font-serif text-lg")).children("Chats"),
          h.span
            .class(
              cn(
                "rounded-full bg-muted px-2 py-0.5 text-[11px] text-muted-foreground tabular-nums",
              ),
            )
            .children(String(h.props.chats.length)),
          h.div.class(cn("ml-auto flex items-center gap-1")).children(
            h.button
              .class(
                cn(
                  "inline-flex h-9 items-center gap-1.5 rounded-md bg-primary px-3 text-xs font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:opacity-40 sm:h-8 sm:px-2.5",
                ),
              )
              .attrs({ type: "button", title: "Start a new chat" })
              .disabled(model.working !== "idle")
              .on("click", ChatsPanelMessage.ClickedQuickNew())
              .children(Icon(h, Plus, "size-3.5"), "New"),
            canCustomize &&
              h.button
                .class(
                  cn(
                    "flex size-9 items-center justify-center rounded-md border border-border text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-8",
                    model.newOptions && "border-primary/50 bg-accent text-foreground",
                  ),
                )
                .attrs({
                  type: "button",
                  "aria-label": "New chat options",
                  "aria-expanded": model.newOptions ? "true" : "false",
                  title: "Name a new chat or choose an opening greeting",
                })
                .on("click", ChatsPanelMessage.ToggledNewOptions())
                .children(Icon(h, SlidersHorizontal, "size-3.5")),
            h.button
              .class(
                cn(
                  "flex size-10 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-8",
                ),
              )
              .attrs({ type: "button", "aria-label": "Close chats" })
              .on("click", ChatsPanelMessage.ClickedClose())
              .children(Icon(h, X, "size-4")),
          ),
        ),
      canCustomize &&
        model.newOptions &&
        NewChatDrawer(h, {
          name: model.newName,
          greeting: model.greeting,
          greetings: h.props.greetings,
          creating: model.working === "creating",
          onName: (text) => ChatsPanelMessage.UpdatedNewName({ text }),
          onGreeting: (index) => ChatsPanelMessage.PickedGreeting({ index }),
          onSubmit: ChatsPanelMessage.SubmittedCustomNew(),
          onCancel: ChatsPanelMessage.CancelledNewOptions(),
        }),
      Controls(h, model, h.props.chats.length),
      ChatsBody(h, model, h.props, shown, hits, searching),
    );
});

const revisionFor = (props: typeof ChatsPanelProps.Type, chat: string): string | null =>
  chat === props.activeChat ? props.activeRevision : null;

/** Side panel for browsing, searching, creating, renaming, and deleting a character or group's chats. */
export const ChatsPanelNoDeps = ChatsPanelDef.make({
  init: () => ({
    query: "",
    sort: "recent",
    newOptions: false,
    newName: "",
    greeting: 0,
    renaming: null,
    deleting: null,
    working: "idle",
    error: "",
  }),
  update: {
    UpdatedQuery: ($, { text }) => $.evolve({ query: text }),
    PickedSort: ($, { sort }) => $.evolve({ sort }),
    ClickedChat: ($, { chat }) => $.emit(ChatsPanelEvents.Picked({ chat, at: null })),
    ClickedHit: ($, { chat, message }) => $.emit(ChatsPanelEvents.Picked({ chat, at: message })),
    ClickedQuickNew: ($) =>
      $.model.working !== "idle"
        ? $.model
        : $.evolve({ working: "creating", error: "", newOptions: false }).run(
            StartChat.make({ owner: $.props.owner, name: null, greeting: 0 }),
          ),
    ToggledNewOptions: ($) =>
      $.evolve({ newOptions: (open) => !open, error: "", renaming: null, deleting: null }),
    UpdatedNewName: ($, { text }) => $.evolve({ newName: text }),
    PickedGreeting: ($, { index }) => $.evolve({ greeting: index }),
    SubmittedCustomNew: ($) => {
      if ($.model.working !== "idle") return $.model;
      const trimmed = $.model.newName.trim();
      return $.evolve({ working: "creating", error: "" }).run(
        StartChat.make({
          owner: $.props.owner,
          name: trimmed === "" ? null : trimmed,
          greeting: $.model.greeting,
        }),
      );
    },
    CancelledNewOptions: ($) => $.evolve({ newOptions: false, newName: "", greeting: 0 }),
    ClickedRename: ($, { chat }) =>
      $.evolve({ renaming: { chat, draft: chat }, deleting: null, error: "" }),
    UpdatedRename: ($, { text }) =>
      $.evolve({ renaming: (cur) => (cur === null ? null : { ...cur, draft: text }) }),
    SubmittedRename: ($) => {
      const current = $.model.renaming;
      if (current === null || $.model.working !== "idle") return $.model;
      const next = current.draft.trim();
      if (next === "" || next === current.chat) return $.evolve({ renaming: null });
      return $.evolve({ working: "renaming", error: "" }).run(
        RenameListedChat.make({
          owner: $.props.owner,
          chat: current.chat,
          name: next,
          revision: revisionFor($.props, current.chat),
        }),
      );
    },
    CancelledRename: ($) => $.evolve({ renaming: null }),
    ClickedDelete: ($, { chat }) => $.evolve({ deleting: chat, renaming: null, error: "" }),
    ConfirmedDelete: ($) => {
      const chat = $.model.deleting;
      if (chat === null || $.model.working !== "idle") return $.model;
      return $.evolve({ working: "deleting", error: "" }).run(
        DeleteListedChat.make({
          owner: $.props.owner,
          chat,
          revision: revisionFor($.props, chat),
        }),
      );
    },
    CancelledDelete: ($) => $.evolve({ deleting: null }),
    ClickedClose: ($) => $.emit(ChatsPanelEvents.RequestedClose()),
    PressedEscape: ($) => {
      if ($.model.renaming !== null) return $.evolve({ renaming: null });
      if ($.model.deleting !== null) return $.evolve({ deleting: null });
      if ($.model.newOptions) return $.evolve({ newOptions: false });
      return $.emit(ChatsPanelEvents.RequestedClose());
    },
    SucceededStartChat: ($, { chat }) =>
      $.evolve({ working: "idle", newOptions: false, newName: "", greeting: 0, error: "" }).emit(
        ChatsPanelEvents.Created({ chat }),
      ),
    SucceededRenameChat: ($, { oldName, newName }) => {
      const step = $.evolve({ working: "idle", renaming: null, error: "" });
      return oldName === $.props.activeChat
        ? step.emit(ChatsPanelEvents.RenamedActive({ chat: newName }))
        : step;
    },
    SucceededDeleteChat: ($, { chat }) => {
      const step = $.evolve({ working: "idle", deleting: null, error: "" });
      return chat === $.props.activeChat ? step.emit(ChatsPanelEvents.DeletedActive()) : step;
    },
    FailedAction: ($, { reason }) => $.evolve({ working: "idle", error: reason }),
  },
  subscriptions: () => [
    HtmlSubscription.onDocument(
      "keydown",
      ({ key, defaultPrevented }) =>
        key === "Escape" && !defaultPrevented ? ChatsPanelMessage.PressedEscape() : undefined,
      { preventDefault: true },
    ),
  ],
  view,
});

export const ChatsPanel = ChatsPanelNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      SearchOwnerChats.layer,
      StartChat.layer,
      RenameListedChat.layer,
      DeleteListedChat.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
