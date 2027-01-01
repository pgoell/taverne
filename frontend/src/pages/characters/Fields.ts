import type { Html } from "@effect/ui/html";
import {
  BookOpen,
  Copy,
  Download,
  ExternalLink,
  ImageUp,
  Maximize2,
  MessageCircle,
  Plus,
  Star,
  Trash2,
  WandSparkles,
  X,
} from "lucide";
import { pictureUrl } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { input, Panel, quietButton } from "../../components/ui/Panel.ts";
import type { CardData } from "../../queries/characters/ReadCard.ts";
import { AppRoute, assistantUrl, chatUrl } from "../../routes.ts";
import { CharacterMessage } from "./actions.ts";
import { TagPicker } from "./TagPicker.ts";

/** One text field of a V2 card, by its key in `data`. */
export interface TextField {
  readonly key: string;
  readonly label: string;
  readonly hint: string;
  readonly rows: number;
}

/** The fields that make up who the character is and where the story starts. */
export const story: ReadonlyArray<TextField> = [
  {
    key: "description",
    label: "Description",
    hint: "Who they are, how they look, what they want.",
    rows: 8,
  },
  {
    key: "personality",
    label: "Personality",
    hint: "A short summary of their temperament.",
    rows: 3,
  },
  { key: "scenario", label: "Scenario", hint: "The situation the chat opens in.", rows: 3 },
  {
    key: "mes_example",
    label: "Example dialogue",
    hint: "Lines that show their voice, each block after <START>.",
    rows: 6,
  },
];

/** What the card's creator tells the people who use it, in Markdown and HTML. */
export const notes: TextField = {
  key: "creator_notes",
  label: "Creator notes",
  hint: "Shown to people, never sent to the model.",
  rows: 4,
};

/** The fields most cards leave empty: prompt overrides and credits. */
export const advanced: ReadonlyArray<TextField> = [
  {
    key: "system_prompt",
    label: "System prompt",
    hint: "Replaces the preset's main prompt for this character.",
    rows: 4,
  },
  {
    key: "post_history_instructions",
    label: "Post-history instructions",
    hint: "Sent after the chat, closest to the reply.",
    rows: 3,
  },
  { key: "creator", label: "Creator", hint: "", rows: 1 },
  { key: "character_version", label: "Version", hint: "", rows: 1 },
];

/** A card field's value as the editor shows it: the draft's when it has one. */
export const fieldOf = (card: CardData, draft: CardData, key: string) => draft[key] ?? card[key];

/** A field's text, or empty when it holds something else. */
export const textOf = (value: unknown): string => (typeof value === "string" ? value : "");

/** A field's list of texts, or an empty list when it holds something else. */
export const textsOf = (value: unknown): ReadonlyArray<string> =>
  Array.isArray(value) ? value.filter((item): item is string => typeof item === "string") : [];

type H = Html.H<CharacterMessage>;

const Label = (h: H, field: TextField) =>
  h.span
    .class(cn("flex flex-col gap-0.5 sm:flex-row sm:items-baseline sm:justify-between sm:gap-3"))
    .children(
      h.span.class(cn("text-sm font-medium")).children(field.label),
      field.hint !== "" && h.span.class(cn("text-xs text-muted-foreground")).children(field.hint),
    );

/** A labelled box for one text field. */
export const Field = (h: H, field: TextField, value: string) =>
  h.label.class(cn("flex flex-col gap-1.5")).children(
    Label(h, field),
    field.rows === 1
      ? h.input
          .class(input)
          .value(value)
          .on("input", ({ value }) => CharacterMessage.UpdatedField({ key: field.key, value }))
      : h.textarea
          .class(cn(input, "h-auto py-2 leading-6"))
          .attr("rows", String(field.rows))
          .value(value)
          .on("input", ({ value }) => CharacterMessage.UpdatedField({ key: field.key, value })),
  );

/** The first message and the alternate greetings a new chat can open with. */
export const Greetings = (h: H, first: string, alternates: ReadonlyArray<string>) =>
  Panel(h, "Greetings", "A new chat opens with the first; the others are its swipes.").children(
    Field(h, { key: "first_mes", label: "First message", hint: "", rows: 6 }, first),
    ...alternates.map((text, index) =>
      h.div.class(cn("flex flex-col gap-1.5")).children(
        h.span.class(cn("flex items-center justify-between text-sm font-medium")).children(
          `Alternate greeting ${index + 1}`,
          h.button
            .class(cn(quietButton, "h-9 px-2 sm:h-7"))
            .attrs({ type: "button", "aria-label": `Remove greeting ${index + 1}` })
            .on("click", CharacterMessage.ClickedRemoveGreeting({ index }))
            .children(Icon(h, X, "size-4")),
        ),
        h.textarea
          .class(cn(input, "h-auto py-2 leading-6"))
          .attrs({ rows: "4", "aria-label": `Alternate greeting ${index + 1}` })
          .value(text)
          .on("input", ({ value }) => CharacterMessage.UpdatedGreeting({ index, text: value })),
      ),
    ),
    h.button
      .class(cn(quietButton, "self-start"))
      .attr("type", "button")
      .on("click", CharacterMessage.ClickedAddGreeting())
      .children(Icon(h, Plus, "size-4"), "Add greeting"),
  );

/** The lorebook a card links (`extensions.world`), the draft's when it has one. */
export const worldOf = (card: CardData, draft: CardData): string => {
  const linked = (data: CardData) => {
    const extensions = data.extensions;
    return typeof extensions === "object" && extensions !== null && !Array.isArray(extensions)
      ? (extensions as { readonly world?: unknown }).world
      : undefined;
  };
  return textOf(linked(draft) ?? linked(card));
};

/** The options of the lorebook picker: none, the linked one when the list lacks it, then the list. */
export const worldOptions = (
  names: ReadonlyArray<string> | undefined,
  current: string,
): ReadonlyArray<{ readonly value: string; readonly label: string }> => [
  { value: "", label: "None" },
  ...(current !== "" && !(names ?? []).includes(current)
    ? [{ value: current, label: names === undefined ? current : `${current} (missing)` }]
    : []),
  ...(names ?? []).map((name) => ({ value: name, label: name })),
];

/** Counts the entries inside an embedded `character_book`, or 0 when absent/empty. */
export const embeddedBookCount = (card: CardData): number => {
  const book = card.character_book;
  if (typeof book !== "object" || book === null || Array.isArray(book)) return 0;
  const entries = (book as { readonly entries?: unknown }).entries;
  if (Array.isArray(entries)) return entries.length;
  if (typeof entries === "object" && entries !== null) return Object.keys(entries).length;
  return 0;
};

/** The picker for the lorebook every chat with the character draws on. */
export const WorldPicker = (h: H, names: ReadonlyArray<string> | undefined, current: string) =>
  h.div.class(cn("flex flex-col gap-1.5")).children(
    h.span
      .class(cn("flex flex-col gap-0.5 sm:flex-row sm:items-baseline sm:justify-between sm:gap-3"))
      .children(
        h.span.class(cn("text-sm font-medium")).children("Primary lorebook"),
        current !== ""
          ? h.a
              .class(cn("inline-flex items-center gap-1 text-xs text-primary hover:underline"))
              .attr("href", AppRoute.print(AppRoute.Worlds({ search: { name: current } })))
              .children("Open", Icon(h, ExternalLink, "size-3"))
          : h.span
              .class(cn("text-xs text-muted-foreground"))
              .children("Every chat with them draws on it."),
      ),
    h.select
      .class(cn(input, "px-2"))
      .attr("aria-label", "Primary lorebook")
      .value(current)
      .on("change", ({ value }) => CharacterMessage.PickedWorld({ name: value }))
      .children(
        ...worldOptions(names, current).map((option) =>
          h.option.attr("value", option.value).children(option.label),
        ),
      ),
  );

/** Additional lorebooks (`charLore`) and embedded `character_book` extraction. */
export const CharacterLorebooks = (
  h: H,
  options: {
    readonly names: ReadonlyArray<string> | undefined;
    readonly extra: ReadonlyArray<string>;
    readonly embeddedCount: number;
  },
) => {
  const available = (options.names ?? []).filter((name) => !options.extra.includes(name));
  return h.div.class(cn("flex flex-col gap-3")).children(
    h.div.class(cn("flex flex-col gap-1.5")).children(
      h.span
        .class(
          cn("flex flex-col gap-0.5 sm:flex-row sm:items-baseline sm:justify-between sm:gap-3"),
        )
        .children(
          h.span.class(cn("text-sm font-medium")).children("Additional lorebooks"),
          h.span
            .class(cn("text-xs text-muted-foreground"))
            .children("Extra books linked via SillyTavern charLore."),
        ),
      options.extra.length > 0 &&
        h.div.class(cn("flex flex-wrap gap-1.5")).children(
          ...options.extra.map((name) =>
            h.span
              .class(
                cn(
                  "inline-flex min-h-8 items-center gap-1 rounded-full border border-border bg-black/20 pr-1 pl-2.5 text-xs",
                ),
              )
              .children(
                h.a
                  .class(cn("hover:text-primary hover:underline"))
                  .attr("href", AppRoute.print(AppRoute.Worlds({ search: { name } })))
                  .children(name),
                h.button
                  .class(
                    cn(
                      "flex size-7 items-center justify-center rounded-full text-muted-foreground hover:bg-black/30 hover:text-destructive sm:size-5",
                    ),
                  )
                  .attrs({ type: "button", "aria-label": `Remove ${name}` })
                  .on("click", CharacterMessage.RemovedExtraWorld({ name }))
                  .children(Icon(h, X, "size-3")),
              ),
          ),
        ),
      available.length > 0 &&
        h.select
          .class(cn(input, "px-2"))
          .attr("aria-label", "Add additional lorebook")
          .value("")
          .on("change", ({ value }) =>
            value === "" ? undefined : CharacterMessage.AddedExtraWorld({ name: value }),
          )
          .children(
            h.option.attr("value", "").children("Add additional lorebook…"),
            ...available.map((name) => h.option.attr("value", name).children(name)),
          ),
    ),
    options.embeddedCount > 0 &&
      h.div
        .class(
          cn(
            "flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border bg-black/15 px-3 py-2 text-xs",
          ),
        )
        .children(
          h.span
            .class(cn("inline-flex items-center gap-1.5 text-muted-foreground"))
            .children(
              Icon(h, BookOpen, "size-3.5 text-primary"),
              `Embedded character_book (${options.embeddedCount} ${options.embeddedCount === 1 ? "entry" : "entries"})`,
            ),
          h.button
            .class(cn(quietButton, "h-9 px-2.5 text-xs sm:h-7"))
            .attr("type", "button")
            .on("click", CharacterMessage.ClickedExtractWorld())
            .children("Extract to lorebook"),
        ),
  );
};

const mobilePill = cn(
  quietButton,
  "h-9 justify-center border border-border bg-black/15 px-2.5 text-xs md:w-full md:justify-start md:border-0 md:bg-transparent md:px-3 md:text-sm",
);

const shortFull = (h: H, short: string, full: string) => [
  h.span.class(cn("md:hidden")).children(short),
  h.span.class(cn("hidden md:inline")).children(full),
];

const Portrait = (h: H, card: string | null, name: string, picture: number) => {
  const version = picture === 0 ? undefined : picture;
  return h.div
    .class(
      cn(
        "group/portrait relative aspect-[2/3] w-28 shrink-0 overflow-hidden rounded-xl border border-border bg-black/30 shadow-2xl md:w-full",
      ),
    )
    .children(
      card !== null &&
        h.button
          .class(cn("absolute inset-0 cursor-zoom-in bg-cover bg-top bg-(image:--picture)"))
          .style({ "--picture": `url("${pictureUrl(card, version)}")` })
          .attrs({
            type: "button",
            "aria-label": `View full image of ${name || card}`,
            title: "View full image",
          })
          .on("click", CharacterMessage.ClickedPortrait()),
      card !== null &&
        h.span
          .class(
            cn(
              "pointer-events-none absolute top-2 right-2 flex size-7 items-center justify-center rounded-full bg-black/55 text-foreground opacity-75 backdrop-blur-xs transition-opacity md:top-3 md:right-3 md:size-8 pointer-fine:opacity-0 pointer-fine:group-hover/portrait:opacity-100",
            ),
          )
          .children(Icon(h, Maximize2, "size-3.5 md:size-4")),
      card === null
        ? h.p
            .class(
              cn(
                "absolute inset-0 flex items-center justify-center p-3 text-center text-xs text-muted-foreground md:p-6 md:text-sm",
              ),
            )
            .children("Add a picture once created.")
        : h.label
            .class(
              cn(
                "absolute inset-x-1.5 bottom-1.5 flex cursor-pointer items-center justify-center gap-1.5 rounded-md bg-black/65 py-1.5 text-xs backdrop-blur transition-colors hover:bg-black/80 md:inset-x-3 md:bottom-3 md:gap-2 md:py-2 md:text-sm",
              ),
            )
            .children(
              Icon(h, ImageUp, "size-3.5 md:size-4"),
              ...shortFull(h, "Photo", "Change picture"),
              h.input
                .class(cn("sr-only"))
                .attrs({ type: "file", accept: "image/png,image/jpeg,image/webp,image/gif" })
                .value("")
                .on("change", ({ files }) => CharacterMessage.ChosePicture({ files })),
            ),
    );
};

/** Portrait, primary actions, secondary card controls, and tag picker sidebar. */
export const CharacterSide = (
  h: H,
  options: {
    readonly card: string | null;
    readonly name: string;
    readonly data: CardData;
    readonly picture: number;
    readonly confirmingDelete: boolean;
  },
) => {
  const { card, name, data, picture, confirmingDelete } = options;
  const fav = (data.extensions as { fav?: unknown } | undefined)?.fav === true;
  return h.aside.class(cn("flex w-full shrink-0 flex-col gap-3 md:w-72")).children(
    h.div
      .class(
        cn(
          "flex items-start gap-3.5 rounded-xl border border-border bg-glass-strong p-3 md:contents",
        ),
      )
      .children(
        Portrait(h, card, name, picture),
        card !== null &&
          h.div.class(cn("flex min-w-0 flex-1 flex-col gap-1.5 md:flex-none md:gap-0.5")).children(
            h.a
              .class(
                cn(
                  "inline-flex h-9 w-full items-center justify-center gap-2 rounded-md bg-primary px-3 text-sm font-semibold text-primary-foreground transition-colors hover:bg-primary/90 md:hidden",
                ),
              )
              .attr("href", chatUrl(card))
              .children(Icon(h, MessageCircle, "size-4"), "Chat"),
            h.button
              .class(cn(mobilePill, fav && "text-dialogue"))
              .attr("type", "button")
              .on("click", CharacterMessage.ClickedFavourite())
              .children(
                Icon(h, Star, cn("size-4", fav && "fill-current")),
                fav ? "Favourited" : "Favourite",
              ),
            h.a
              .class(cn(mobilePill, "hidden md:inline-flex"))
              .attr("href", chatUrl(card))
              .children(Icon(h, MessageCircle, "size-4"), "Chat"),
            h.a
              .class(mobilePill)
              .attr("href", assistantUrl(card))
              .children(
                Icon(h, WandSparkles, "size-4 text-primary md:text-current"),
                ...shortFull(h, "Assistant", "Edit with the assistant"),
              ),
          ),
      ),
    card !== null &&
      h.div.class(cn("grid grid-cols-3 gap-1.5 md:flex md:flex-col md:gap-0.5")).children(
        h.a
          .class(mobilePill)
          .attrs({
            href: `/api/characters/${encodeURIComponent(card)}/export`,
            download: `${card}.png`,
          })
          .children(
            Icon(h, Download, "size-3.5 md:size-4"),
            ...shortFull(h, "Export", "Export card"),
          ),
        h.button
          .class(mobilePill)
          .attr("type", "button")
          .on("click", CharacterMessage.ClickedDuplicate())
          .children(Icon(h, Copy, "size-3.5 md:size-4"), "Duplicate"),
        h.button
          .class(
            cn(
              mobilePill,
              "hover:text-destructive",
              confirmingDelete && "border-destructive/40 bg-destructive/15 text-destructive",
            ),
          )
          .attr("type", "button")
          .on("click", CharacterMessage.ClickedDelete())
          .children(Icon(h, Trash2, "size-3.5 md:size-4"), confirmingDelete ? "Confirm" : "Delete"),
      ),
    card !== null && TagPicker(h, { key: card, props: { card } }),
  );
};
