import { Component, Head, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { MessageSquare, Search as SearchIcon, X } from "lucide";
import type { Characters_Entry, Chats_Found } from "../../api/generated.ts";
import { Taverne, thumbnailUrl } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { pageSurface } from "../../components/ui/glass.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { ListCharacters } from "../../queries/characters/ListCharacters.ts";
import { SearchChats } from "../../queries/chats/SearchChats.ts";
import { chatUrl, groupChatUrl } from "../../routes.ts";

const SearchMessage = UiSchema.TaggedEnum({ UpdatedText: { text: Schema.String } });
type SearchMessage = typeof SearchMessage.Type;

const SearchModel = Schema.Struct({ text: Schema.String });
type SearchModel = typeof SearchModel.Type;

type H = Html.H<SearchMessage>;

const reach = 90;

/** The part of `text` around the first `term`, without markdown marks, split so the term can be marked. */
export const excerpt = (
  text: string,
  term: string,
  window = reach,
): readonly [string, string, string] => {
  const flat = text.replace(/\*+|_{2}/g, "").replace(/\s+/g, " ");
  const at = flat.toLowerCase().indexOf(term.toLowerCase());
  if (at < 0) return [flat.slice(0, window * 2), "", ""];
  const start = Math.max(0, at - window);
  const end = Math.min(flat.length, at + term.length + window);
  return [
    (start > 0 ? "…" : "") + flat.slice(start, at),
    flat.slice(at, at + term.length),
    flat.slice(at + term.length, end) + (end < flat.length ? "…" : ""),
  ];
};

const matches = (character: Characters_Entry, term: string) => {
  const lower = term.toLowerCase();
  return (
    character.name.toLowerCase().includes(lower) ||
    character.tags.some((tag) => tag.toLowerCase().includes(lower))
  );
};

const CharacterHit = (h: H, character: Characters_Entry) =>
  h.a
    .class(
      cn(
        "flex items-center gap-3 rounded-lg border border-border bg-black/15 p-2 pr-4 transition-colors hover:bg-accent",
      ),
    )
    .attr("href", chatUrl(character.stem))
    .children(
      h.img
        .class(cn("size-10 shrink-0 rounded-full object-cover object-top ring-2 ring-border"))
        .attrs({ loading: "lazy", src: thumbnailUrl(character.stem), alt: "" }),
      h.span
        .class(cn("min-w-0"))
        .children(
          h.span.class(cn("block truncate font-serif")).children(character.name),
          h.span
            .class(cn("block truncate text-xs text-muted-foreground"))
            .children(character.tags.join(", ")),
        ),
    );

const MessageHit = (h: H, found: Chats_Found, term: string) => {
  const [before, hit, after] = excerpt(found.text, term);
  const card = found.card ?? null;
  const body = [
    h.span
      .class(cn("flex items-center gap-2 text-xs text-muted-foreground"))
      .children(
        card === null
          ? Icon(h, MessageSquare, "size-4 shrink-0")
          : h.img
              .class(cn("size-5 shrink-0 rounded-full object-cover object-top"))
              .attrs({ loading: "lazy", src: thumbnailUrl(card), alt: "" }),
        h.span.class(cn("truncate")).children(`${found.chat} · #${found.message}`),
      ),
    h.span
      .class(cn("mt-1 block break-words text-sm leading-relaxed text-foreground/85"))
      .children(
        before,
        h.mark.class(cn("rounded-sm bg-primary/30 text-foreground")).children(hit),
        after,
      ),
  ];
  const look = "block rounded-lg border border-border bg-black/15 px-4 py-3";
  const group = found.group ?? null;
  const href =
    card !== null
      ? chatUrl(card, found.chat, found.message)
      : group !== null
        ? groupChatUrl(group, found.chat, found.message)
        : null;
  return href === null
    ? h.div.class(cn(look)).children(...body)
    : h.a
        .class(cn(look, "transition-colors hover:bg-accent"))
        .attr("href", href)
        .children(...body);
};

const Heading = (h: H, text: string) =>
  h.h2.class(cn("mt-2 text-sm font-semibold text-muted-foreground")).children(text);

const SearchDef = Html.component({
  name: "SearchPage",
  props: Schema.Struct({ q: Schema.String }),
  model: SearchModel,
  message: SearchMessage,
  queries: {
    characters: { query: ListCharacters, args: () => ({}) },
    found: {
      query: SearchChats,
      debounce: "300 millis",
      args: ({ model }) => (model.text.trim().length < 2 ? undefined : { q: model.text.trim() }),
    },
  },
});

const view = SearchDef.fragment((h, model: SearchModel) => {
  const term = model.text.trim();
  const characters = AsyncResult.getOrElse(h.queries.characters, () => []).filter(
    (character) => term !== "" && matches(character, term),
  );
  const found = AsyncResult.getOrElse(h.queries.found, () => []);
  const searching = term.length >= 2;
  return h.main.class(cn(pageSurface, "flex min-w-0 flex-1 flex-col overflow-hidden")).children(
    h.header.class(cn("shrink-0 border-b border-border p-3 sm:px-5")).children(
      h.div
        .class(
          cn(
            "flex items-center gap-2 rounded-xl border border-border bg-input pr-1.5 pl-3 focus-within:border-primary/50",
          ),
        )
        .children(
          Icon(h, SearchIcon, "size-4 shrink-0 text-muted-foreground"),
          h.input
            .class(cn("h-10 min-w-0 flex-1 bg-transparent text-base outline-none sm:text-[15px]"))
            .attrs({
              type: "text",
              inputmode: "search",
              role: "searchbox",
              enterkeyhint: "search",
              placeholder: "Search characters and every chat",
              "aria-label": "Search",
              autofocus: "true",
            })
            .value(model.text)
            .on("input", ({ value }) => SearchMessage.UpdatedText({ text: value })),
          model.text !== "" &&
            h.button
              .class(
                cn(
                  "flex size-9 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-8",
                ),
              )
              .attrs({ type: "button", "aria-label": "Clear search" })
              .on("click", SearchMessage.UpdatedText({ text: "" }))
              .children(Icon(h, X, "size-4")),
        ),
    ),
    h.div
      .class(cn("flex-1 overflow-y-auto"))
      .children(
        h.div
          .class(cn("mx-auto flex max-w-3xl flex-col gap-2 p-3 sm:p-6"))
          .children(
            term === "" &&
              h.p
                .class(cn("m-auto py-10 text-center text-sm text-muted-foreground"))
                .children("Find a character by name or tag, or a line from any chat."),
            characters.length > 0 && Heading(h, `Characters (${characters.length})`),
            characters.length > 0 &&
              h.div
                .class(cn("grid gap-2 sm:grid-cols-2"))
                .children(...characters.map((character) => CharacterHit(h, character))),
            searching && found.length > 0 && Heading(h, `In chats (${found.length})`),
            ...(searching ? found.map((hit) => MessageHit(h, hit, term)) : []),
            searching &&
              AsyncResult.isWaiting(h.queries.found) &&
              found.length === 0 &&
              h.p
                .class(cn("py-8 text-center text-sm text-muted-foreground"))
                .children("Searching chats…"),
            term.length === 1 &&
              characters.length === 0 &&
              h.p
                .class(cn("py-10 text-center text-sm text-muted-foreground"))
                .children("Type one more character to search chat messages."),
            searching &&
              AsyncResult.isSuccess(h.queries.found) &&
              found.length === 0 &&
              characters.length === 0 &&
              h.p
                .class(cn("py-10 text-center text-sm text-muted-foreground"))
                .children("Nothing found."),
            AsyncResult.isFailure(h.queries.found) &&
              h.p
                .class(cn("text-sm text-destructive"))
                .attr("role", "alert")
                .children("Chats could not be searched."),
          ),
      ),
  );
});

/** Search over the characters' names and tags and the text of every chat. */
export const SearchPageNoDeps = SearchDef.make({
  init: ({ props }) => ({ text: props.q }),
  update: { UpdatedText: ($, { text }) => $.evolve({ text }) },
  head: () => [Head.title("Search")],
  view,
});

export const SearchPage = SearchPageNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ListCharacters.layer, SearchChats.layer).pipe(Layer.provide(Taverne.layer())),
  ),
);
