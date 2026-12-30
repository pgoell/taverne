import type { Html } from "@effect/ui/html";
import {
  ArrowUpDown,
  FileUp,
  KeyRound,
  Maximize2,
  Pencil,
  Plus,
  RefreshCw,
  Search,
  Star,
  X,
} from "lucide";
import type { Characters_Entry, Chats_RecentChat } from "../../api/generated.ts";
import { pictureUrl, portraitUrl } from "../../api/Taverne.ts";
import { ago } from "../../components/ago/ago.ts";
import type { LightboxItem } from "../../components/lightbox/Lightbox.ts";
import { cn } from "../../components/ui/cn.ts";
import { Icon } from "../../components/ui/Icon.ts";
import type { Group } from "../../queries/characters/ListGroups.ts";
import { AppRoute, chatUrl } from "../../routes.ts";
import { GroupCard } from "../characters/GroupCard.ts";
import { Snippet } from "./Snippet.ts";
import {
  type Chip,
  chipStyle,
  dotStyle,
  hasTag,
  manualImportHint,
  partitionChips,
  SORT_OPTIONS,
  type SortOrder,
} from "./tagChips.ts";

/** Responsive card grid shared by characters and groups on the home page. */
export const grid = cn(
  "grid grid-cols-[repeat(auto-fill,minmax(9rem,1fr))] gap-3 sm:grid-cols-[repeat(auto-fill,minmax(10.5rem,1fr))] sm:gap-4",
);

export const button = cn(
  "inline-flex h-9 items-center gap-2 rounded-md px-4 text-sm font-semibold transition-colors",
);

export const smallButton = cn(
  "inline-flex h-7 items-center gap-1.5 rounded-md px-2.5 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
);

const picture = (card: string, version?: number) => ({
  "--picture": `url("${portraitUrl(card, version)}")`,
});

/** Full-resolution image viewer entry for one character card. */
export const lightboxItemOf = (
  character: Characters_Entry,
  chat: string | undefined,
): LightboxItem => ({
  src: pictureUrl(character.stem, character.modified),
  preview: portraitUrl(character.stem, character.modified),
  title: character.name,
  chatHref: chatUrl(character.stem, chat),
  editHref: AppRoute.print(AppRoute.Character({ params: { card: character.stem } })),
});

/** The banner at the top of Home for resuming the most recent chat. */
export const Hero = <M>(
  h: Html.H<M>,
  chat: Chats_RecentChat,
  modified: number | undefined,
  inspect: M,
) =>
  h.section
    .class(
      cn(
        "relative flex min-h-56 shrink-0 items-end gap-6 overflow-hidden rounded-xl bg-cover bg-[center_30%] bg-(image:--picture) p-4 sm:h-64 sm:p-6",
      ),
    )
    .style(picture(chat.card, modified))
    .children(
      h.div.class(cn("absolute inset-0 bg-linear-to-r from-background from-30% to-background/30")),
      h.button
        .class(
          cn(
            "group/hero relative hidden aspect-[2/3] w-36 shrink-0 cursor-zoom-in overflow-hidden rounded-lg bg-cover bg-center bg-(image:--picture) shadow-2xl shadow-black/60 sm:block",
          ),
        )
        .style(picture(chat.card, modified))
        .attrs({
          type: "button",
          "aria-label": `View image of ${chat.card}`,
          title: "View full image",
        })
        .on("click", inspect)
        .children(
          h.span
            .class(
              cn(
                "absolute right-2 bottom-2 flex size-7 items-center justify-center rounded-full bg-black/55 text-foreground opacity-0 transition-opacity group-hover/hero:opacity-100",
              ),
            )
            .children(Icon(h, Maximize2, "size-3.5")),
        ),
      h.div
        .class(cn("relative min-w-0"))
        .children(
          h.p
            .class(cn("text-xs text-muted-foreground"))
            .children(
              [
                "Continue",
                ago(chat.last_date),
                `${chat.messages} ${chat.messages === 1 ? "message" : "messages"}`,
              ]
                .filter((part) => part !== "")
                .join(" · "),
            ),
          h.h1.class(cn("mt-1 mb-2 font-serif text-3xl sm:text-4xl")).children(chat.card),
          h.p
            .class(cn("mb-4 line-clamp-2 max-w-xl leading-relaxed text-foreground/85"))
            .children(...Snippet(h, chat.last_message)),
          h.a
            .class(cn(button, "bg-primary text-primary-foreground hover:bg-primary/90"))
            .attr("href", chatUrl(chat.card, chat.name))
            .children("Continue chat"),
        ),
    );

/** One character card in the home gallery, with chat, edit, and full-image actions. */
export const CharacterCard = <M>(
  h: Html.H<M>,
  character: Characters_Entry,
  recent: { readonly time: string; readonly chat: string | undefined },
  chips: ReadonlyArray<Chip>,
  onInspect: M,
) =>
  h.div
    .class(
      cn(
        "card-cv group relative aspect-[2/3] overflow-hidden rounded-xl border border-border bg-muted transition hover:-translate-y-0.5 hover:border-primary/50 hover:shadow-xl hover:shadow-black/40",
      ),
    )
    .children(
      h.img.class(cn("absolute inset-0 size-full object-cover")).attrs({
        loading: "lazy",
        decoding: "async",
        src: portraitUrl(character.stem, character.modified),
        alt: "",
      }),
      h.a.class(cn("absolute inset-0")).attrs({
        href: chatUrl(character.stem, recent.chat),
        "aria-label": `Chat with ${character.name}`,
      }),
      h.div
        .class(
          cn(
            "absolute top-2.5 left-2.5 flex items-center gap-1.5 transition-opacity pointer-fine:opacity-0 pointer-fine:group-hover:opacity-100 focus-within:opacity-100",
          ),
        )
        .children(
          h.a
            .class(
              cn(
                "flex size-7 items-center justify-center rounded-full bg-black/55 text-foreground transition-colors hover:bg-black/80",
              ),
            )
            .attrs({
              href: AppRoute.print(AppRoute.Character({ params: { card: character.stem } })),
              "aria-label": `Edit ${character.name}`,
              title: "Edit",
            })
            .children(Icon(h, Pencil, "size-3.5")),
          h.button
            .class(
              cn(
                "flex size-7 items-center justify-center rounded-full bg-black/55 text-foreground transition-colors hover:bg-black/80",
              ),
            )
            .attrs({
              type: "button",
              "aria-label": `View image of ${character.name}`,
              title: "View image",
            })
            .on("click", onInspect)
            .children(Icon(h, Maximize2, "size-3.5")),
        ),
      character.fav &&
        h.span
          .class(
            cn(
              "pointer-events-none absolute top-2.5 right-2.5 flex size-7 items-center justify-center rounded-full bg-black/45 text-dialogue",
            ),
          )
          .attr("aria-label", "Favourite")
          .children(Icon(h, Star, "size-3.5 fill-current")),
      h.div
        .class(
          cn(
            "pointer-events-none absolute inset-x-0 bottom-0 bg-linear-to-b from-transparent to-background/95 px-3 pt-12 pb-3",
          ),
        )
        .children(
          h.span.class(cn("block truncate font-serif text-lg")).children(character.name),
          chips.length > 0 &&
            h.span
              .class(cn("mt-1 flex gap-1 overflow-hidden"))
              .children(
                ...chips
                  .slice(0, 3)
                  .map((chip) =>
                    h.span
                      .class(
                        cn(
                          "truncate rounded-full bg-black/50 px-1.5 py-px text-[10px] leading-4 text-foreground/90",
                        ),
                      )
                      .style(chipStyle(chip))
                      .children(chip.name),
                  ),
              ),
          recent.time !== "" &&
            h.span
              .class(cn("mt-0.5 block truncate text-xs text-muted-foreground"))
              .children(`Chatted ${recent.time}`),
        ),
    );

/** The groups section below characters on the home page. */
export const Groups = <M>(h: Html.H<M>, groups: ReadonlyArray<Group>) =>
  h.section.children(
    h.div.class(cn("mb-3 flex flex-wrap items-center gap-2")).children(
      h.h2.class(cn("text-base font-semibold")).children("Groups"),
      h.span.class(cn("text-sm text-muted-foreground")).children(String(groups.length)),
      h.a
        .class(smallButton)
        .attr("href", AppRoute.print(AppRoute.NewGroup()))
        .children(Icon(h, Plus, "size-3.5"), "New group"),
    ),
    groups.length > 0 &&
      h.div.class(cn(grid)).children(...groups.map((group) => GroupCard(h, group))),
  );

/** Search input, sort picker, and multi-tag filter chips for the character library. */
export const LibraryControls = <M>(
  h: Html.H<M>,
  options: {
    readonly query: string;
    readonly sort: SortOrder;
    readonly favourites: boolean;
    readonly selectedTags: ReadonlyArray<string>;
    readonly tagsExpanded: boolean;
    readonly chips: ReadonlyArray<Chip>;
    readonly onQuery: (text: string) => M;
    readonly onSort: (sort: SortOrder) => M;
    readonly onClear: M;
    readonly onToggleFavourites: M;
    readonly onToggleTag: (tag: string) => M;
    readonly onToggleMoreTags: M;
  },
) => {
  const anyActive =
    options.favourites || options.selectedTags.length > 0 || options.query.trim() !== "";
  const { ordered, visible, hiddenCount } = partitionChips(options.chips, options.selectedTags);
  const shownChips = options.tagsExpanded ? ordered : visible;
  return h.div.class(cn("mb-3 flex flex-col gap-2.5")).children(
    h.div.class(cn("flex flex-wrap items-center gap-2")).children(
      h.div.class(cn("relative min-w-0 flex-1 basis-52")).children(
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
              "h-8 w-full rounded-md border border-border bg-input pr-7 pl-8 text-xs outline-none placeholder:text-muted-foreground/70 focus:border-primary/50",
            ),
          )
          .attrs({
            type: "search",
            "aria-label": "Filter characters",
            placeholder: "Filter by name or tag…",
          })
          .value(options.query)
          .on("input", ({ value }) => options.onQuery(value)),
        options.query !== "" &&
          h.button
            .class(
              cn(
                "absolute top-1/2 right-1.5 flex size-5 -translate-y-1/2 items-center justify-center rounded text-muted-foreground hover:bg-accent hover:text-foreground",
              ),
            )
            .attrs({ type: "button", "aria-label": "Clear search" })
            .on("click", options.onQuery(""))
            .children(Icon(h, X, "size-3")),
      ),
      h.label
        .class(
          cn(
            "inline-flex h-8 items-center gap-1.5 rounded-md border border-border bg-input px-2 text-xs text-muted-foreground",
          ),
        )
        .children(
          Icon(h, ArrowUpDown, "size-3.5 shrink-0"),
          h.select
            .class(cn("bg-transparent text-xs text-foreground outline-none"))
            .attr("aria-label", "Sort characters")
            .value(options.sort)
            .on("change", ({ value }) => options.onSort(value as SortOrder))
            .children(
              ...SORT_OPTIONS.map((option) =>
                h.option.attrs({ value: option.id }).children(option.label),
              ),
            ),
        ),
    ),
    h.div
      .class(
        cn(
          options.tagsExpanded
            ? "flex max-h-44 flex-wrap gap-1.5 overflow-y-auto pr-1"
            : "-mx-4 flex w-[calc(100%+2rem)] gap-1.5 overflow-x-auto px-4 pb-1 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden sm:mx-0 sm:w-auto sm:max-w-full sm:flex-wrap sm:overflow-visible sm:px-0 sm:pb-0",
        ),
      )
      .children(
        h.button
          .class(
            cn(
              "inline-flex shrink-0 items-center gap-1.5 rounded-full bg-muted px-3 py-1 text-xs whitespace-nowrap text-muted-foreground transition-colors hover:text-foreground",
              !anyActive && "bg-primary/20 text-foreground",
            ),
          )
          .attrs({ type: "button", "aria-pressed": String(!anyActive) })
          .on("click", options.onClear)
          .children("All"),
        h.button
          .class(
            cn(
              "inline-flex shrink-0 items-center gap-1.5 rounded-full bg-muted px-3 py-1 text-xs whitespace-nowrap text-muted-foreground transition-colors hover:text-foreground",
              options.favourites && "bg-primary/20 text-foreground",
            ),
          )
          .attrs({ type: "button", "aria-pressed": String(options.favourites) })
          .on("click", options.onToggleFavourites)
          .children(Icon(h, Star, "size-3"), "Favourites"),
        ...shownChips.map((chip) => {
          const active = hasTag(options.selectedTags, chip.name);
          return h.button
            .class(
              cn(
                "inline-flex shrink-0 items-center gap-1.5 rounded-full bg-muted px-3 py-1 text-xs whitespace-nowrap text-muted-foreground transition-colors hover:text-foreground",
                active && "bg-primary/20 text-foreground ring-1 ring-primary/40",
              ),
            )
            .attrs({ type: "button", "aria-pressed": String(active) })
            .on("click", options.onToggleTag(chip.name))
            .children(
              h.span
                .class(cn("size-2 rounded-full bg-muted-foreground/50"))
                .style(dotStyle(options.chips, chip.name)),
              chip.name,
            );
        }),
        hiddenCount > 0 &&
          h.button
            .class(
              cn(
                "inline-flex shrink-0 items-center gap-1 rounded-full border border-border bg-transparent px-3 py-1 text-xs whitespace-nowrap text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
              ),
            )
            .attrs({ type: "button", "aria-expanded": String(options.tagsExpanded) })
            .on("click", options.onToggleMoreTags)
            .children(options.tagsExpanded ? "Show less" : `+${hiddenCount} more`),
      ),
  );
};

/** Full-area overlay displayed while dragging character card files onto Home. */
export const DropOverlay = <M>(h: Html.H<M>) =>
  h.div
    .class(
      cn(
        "pointer-events-none fixed inset-4 z-40 flex flex-col items-center justify-center gap-2 rounded-2xl border-2 border-dashed border-primary bg-background/85 p-6 text-center shadow-2xl backdrop-blur-md",
      ),
    )
    .attr("role", "status")
    .children(
      Icon(h, FileUp, "size-10 text-primary"),
      h.p.class(cn("font-serif text-2xl")).children("Drop character cards to import"),
      h.p
        .class(cn("text-xs text-muted-foreground"))
        .children("Supports .png, .json, .charx, and .byaf files"),
    );

/** Empty state when search or tag filters match no characters. */
export const EmptyLibrary = <M>(h: Html.H<M>, onReset: M) =>
  h.div
    .class(
      cn(
        "flex flex-col items-center justify-center gap-2.5 rounded-xl border border-dashed border-border bg-muted/30 px-4 py-10 text-center",
      ),
    )
    .children(
      h.p.class(cn("text-sm text-muted-foreground")).children("No characters match those filters."),
      h.button
        .class(cn(smallButton, "border border-border bg-muted text-foreground"))
        .attr("type", "button")
        .on("click", onReset)
        .children("Clear filters"),
    );

/** Inline URL import form for pasting a card site link on Home. */
export const UrlForm = <M>(
  h: Html.H<M>,
  options: {
    readonly url: string;
    readonly importing: boolean;
    readonly onSubmit: M;
    readonly onInput: (text: string) => M;
    readonly onCancel: M;
  },
) => {
  const manual = manualImportHint(options.url);
  return h.form
    .class(cn("mb-3 flex flex-wrap items-center gap-2"))
    .on("submit", options.onSubmit)
    .children(
      h.input
        .class(
          cn(
            "h-8 min-w-0 flex-1 basis-64 rounded-md border border-border bg-input px-3 text-sm outline-none focus:border-primary/50",
          ),
        )
        .attrs({
          type: "url",
          "aria-label": "Card link",
          placeholder: "A Chub, RisuRealm, Pygmalion or PNG link",
        })
        .value(options.url)
        .on("input", ({ value }) => options.onInput(value))
        .on("keydown", ({ key }) => (key === "Escape" ? options.onCancel : undefined)),
      h.button
        .class(cn(button, "h-8 bg-primary text-primary-foreground hover:bg-primary/90"))
        .attr("type", "submit")
        .disabled(options.importing || options.url.trim() === "" || manual !== null)
        .children(options.importing ? "Importing…" : "Import link"),
      h.button
        .class(smallButton)
        .attr("type", "button")
        .on("click", options.onCancel)
        .children("Cancel"),
      manual !== null &&
        h.p
          .class(cn("w-full text-xs text-muted-foreground"))
          .attr("role", "status")
          .children(
            "JanitorAI links can’t be imported automatically. ",
            manual.downloadPage !== null &&
              h.a
                .class(cn("font-medium text-primary underline underline-offset-2"))
                .attrs({
                  href: manual.downloadPage,
                  target: "_blank",
                  rel: "noopener noreferrer",
                })
                .children("Open on JannyAI"),
            manual.downloadPage !== null
              ? " to download the PNG, then drop it here."
              : "Download the card PNG in your browser, then drop it here.",
          ),
    );
};

/** Prompt banner shown when the active provider has no configured key yet. */
export const KeyBanner = <M>(h: Html.H<M>, provider: string) =>
  h.section
    .class(
      cn(
        "flex flex-wrap items-center gap-3 rounded-xl border border-primary/30 bg-primary/10 px-4 py-3",
      ),
    )
    .attr("role", "status")
    .children(
      Icon(h, KeyRound, "size-5 shrink-0 text-primary"),
      h.p
        .class(cn("min-w-0 flex-1 text-sm"))
        .children(
          h.span.class(cn("font-semibold")).children(`Add a ${provider} key to start chatting. `),
          h.span
            .class(cn("text-muted-foreground"))
            .children("Characters only answer once taverne can reach a model."),
        ),
      h.a
        .class(cn(button, "bg-primary text-primary-foreground hover:bg-primary/90"))
        .attr("href", AppRoute.print(AppRoute.Settings({ search: { section: "connection" } })))
        .children("Add key"),
    );

/** Error state when characters failed to load initially. */
export const CharactersError = <M>(h: Html.H<M>, onRetry: M) =>
  h.div
    .class(cn("flex flex-col items-start gap-3"))
    .attr("role", "alert")
    .children(
      h.p.class(cn("text-destructive")).children("Characters could not be loaded."),
      h.button
        .class(cn(button, "border border-border bg-muted text-foreground hover:bg-accent"))
        .attr("type", "button")
        .on("click", onRetry)
        .children(Icon(h, RefreshCw, "size-4"), "Try again"),
    );

/** Non-blocking banner when refreshing the character list fails. */
export const RefreshBanner = <M>(h: Html.H<M>, onRetry: M) =>
  h.div
    .class(
      cn(
        "mb-3 flex flex-wrap items-center gap-2 rounded-lg border border-destructive/30 bg-destructive/10 px-3 py-2 text-xs",
      ),
    )
    .attr("role", "alert")
    .children(
      h.span.class(cn("min-w-0 flex-1 text-destructive")).children("Couldn't refresh characters."),
      h.button
        .class(smallButton)
        .attr("type", "button")
        .on("click", onRetry)
        .children(Icon(h, RefreshCw, "size-3.5"), "Retry"),
    );
