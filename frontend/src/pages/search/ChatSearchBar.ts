import { Component, Query, UiSchema } from "@effect/ui";
import { Html, HtmlSubscription } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Search as SearchIcon, X } from "lucide";
import { Chats_Found } from "../../api/generated.ts";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { byOwner, Owner } from "../../queries/chats/Owner.ts";
import { ChatsTag } from "../../queries/tags.ts";
import { chatUrl, groupChatUrl } from "../../routes.ts";
import { excerpt } from "./SearchPage.ts";

class SearchInChat extends Query.Service<SearchInChat>()("queries/SearchInChat", {
  args: { owner: Owner, chat: Schema.String, q: Schema.String },
  success: Schema.Array(Chats_Found),
  error: Schema.String,
  staleTime: "30 seconds",
  tags: [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, q }) =>
        withReason(
          taverne.searchChats({
            params: {
              q,
              chat,
              limit: 30,
              ...byOwner<{ readonly card?: string; readonly group?: string }>(owner, {
                card: (card) => ({ card }),
                group: (group) => ({ group }),
              }),
            },
          }),
        );
    }),
  );
}

const ChatSearchMessage = UiSchema.TaggedEnum({
  UpdatedQuery: { text: Schema.String },
  ClickedClose: {},
  PressedEscape: {},
});

const ChatSearchEvents = UiSchema.TaggedEnum({
  RequestedClose: {},
});

const ChatSearchDef = Html.component({
  name: "ChatSearchBar",
  props: Schema.Struct({ owner: Owner, chat: Schema.String }),
  model: Schema.Struct({ query: Schema.String }),
  message: ChatSearchMessage,
  events: ChatSearchEvents,
  queries: {
    hits: {
      query: SearchInChat,
      debounce: "250 millis",
      args: ({ props, model }) =>
        model.query.trim().length < 2
          ? undefined
          : { owner: props.owner, chat: props.chat, q: model.query.trim() },
    },
  },
});

const hitHref = (owner: Owner, chat: string, index: number) =>
  byOwner(owner, {
    card: (card) => chatUrl(card, chat, index),
    group: (group) => groupChatUrl(group, chat, index),
  });

/** Scoped in-chat search bar jumping directly to matching message indices. */
export const ChatSearchBarNoDeps = ChatSearchDef.make({
  init: () => ({ query: "" }),
  update: {
    UpdatedQuery: ($, { text }) => $.evolve({ query: text }),
    ClickedClose: ($) => $.emit(ChatSearchEvents.RequestedClose()),
    PressedEscape: ($) => $.emit(ChatSearchEvents.RequestedClose()),
  },
  subscriptions: () => [
    HtmlSubscription.onDocument(
      "keydown",
      ({ key, defaultPrevented }) =>
        key === "Escape" && !defaultPrevented ? ChatSearchMessage.PressedEscape() : undefined,
      { preventDefault: true },
    ),
  ],
  view: (h, model) => {
    const term = model.query.trim();
    const hits = AsyncResult.getOrElse(h.queries.hits, () => []);
    const active = term.length >= 2;
    return h.div
      .class(cn("border-b border-border bg-black/20 px-3 py-2 sm:px-5"))
      .attr("role", "search")
      .children(
        h.div.class(cn("mx-auto flex max-w-[56rem] items-center gap-2")).children(
          Icon(h, SearchIcon, "size-4 shrink-0 text-muted-foreground"),
          h.input
            .class(
              cn(
                "h-10 min-w-0 flex-1 bg-transparent text-base outline-none placeholder:text-muted-foreground sm:h-8 sm:text-sm",
              ),
            )
            .attrs({
              type: "text",
              inputmode: "search",
              role: "searchbox",
              enterkeyhint: "search",
              placeholder: "Search in this chat…",
              "aria-label": "Search in this chat",
              autofocus: "true",
            })
            .value(model.query)
            .on("input", ({ value }) => ChatSearchMessage.UpdatedQuery({ text: value })),
          active &&
            AsyncResult.isWaiting(h.queries.hits) &&
            h.span.class(cn("shrink-0 text-xs text-muted-foreground")).children("Searching…"),
          active &&
            AsyncResult.isSuccess(h.queries.hits) &&
            h.span
              .class(cn("shrink-0 text-xs text-muted-foreground tabular-nums"))
              .children(`${hits.length} ${hits.length === 1 ? "hit" : "hits"}`),
          h.button
            .class(
              cn(
                "flex size-10 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-8",
              ),
            )
            .attrs({ type: "button", "aria-label": "Close chat search" })
            .on("click", ChatSearchMessage.ClickedClose())
            .children(Icon(h, X, "size-4")),
        ),
        AsyncResult.isFailure(h.queries.hits) &&
          h.p
            .class(cn("mx-auto mt-1.5 max-w-[56rem] text-xs text-destructive"))
            .attr("role", "alert")
            .children("Could not search this chat."),
        active &&
          hits.length > 0 &&
          h.div
            .class(
              cn(
                "mx-auto mt-2 flex max-h-[35dvh] max-w-[56rem] flex-col gap-1.5 overflow-y-auto sm:max-h-52 sm:gap-1",
              ),
            )
            .children(
              ...hits.map((hit) => {
                const [before, matched, after] = excerpt(hit.text, term, 36);
                return h.a
                  .class(
                    cn(
                      "flex items-baseline gap-2 rounded-md border border-border bg-black/20 px-3 py-2.5 text-sm transition-colors hover:bg-accent sm:px-2.5 sm:py-1.5 sm:text-xs",
                    ),
                  )
                  .attr("href", hitHref(h.props.owner, h.props.chat, hit.message))
                  .children(
                    h.span
                      .class(cn("shrink-0 font-mono text-xs text-muted-foreground tabular-nums"))
                      .children(`#${hit.message}`),
                    h.span
                      .class(
                        cn(
                          "min-w-0 flex-1 line-clamp-2 break-words text-foreground/85 sm:line-clamp-1",
                        ),
                      )
                      .children(
                        before,
                        h.mark
                          .class(cn("rounded-sm bg-primary/30 text-foreground"))
                          .children(matched),
                        after,
                      ),
                  );
              }),
            ),
      );
  },
});

export const ChatSearchBar = ChatSearchBarNoDeps.pipe(
  Component.provide(SearchInChat.layer.pipe(Layer.provide(Taverne.layer()))),
);
