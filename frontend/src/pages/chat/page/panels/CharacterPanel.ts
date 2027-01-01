import type { Html } from "@effect/ui/html";
import { Maximize2, Pencil, WandSparkles, X } from "lucide";
import { pictureUrl, portraitUrl } from "../../../../api/Taverne.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { glass } from "../../../../components/ui/glass.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import type { Character } from "../../../../queries/characters/ReadCharacter.ts";
import type { Owner } from "../../../../queries/chats/Owner.ts";
import type { MediaPolicy } from "../../../../queries/settings/media/ReadExternalMedia.ts";
import { AppRoute, assistantUrl } from "../../../../routes.ts";
import { ChatWorldPicker } from "../../../worlds/ChatWorldPicker.ts";
import { ChatPageMessage } from "../../actions.ts";
import { ChatQuickReplySets } from "../../extensions/quickReplies/ChatSets.ts";
import { Prose, render } from "../../messages/prose/Prose.ts";
import { BlockedMedia } from "../../messages/UndoBar.ts";

const Row = <M>(h: Html.H<M>, label: string, value: string) =>
  h.div
    .class(cn("flex items-center justify-between gap-4 text-sm"))
    .children(
      h.span.class(cn("text-muted-foreground")).children(label),
      h.span.class(cn("truncate")).children(value),
    );

/**
 * A card's creator notes as SillyTavern shows them: Markdown and HTML,
 * rendered like a message and held to the same media policy.
 */
const CreatorNotes = (
  h: Html.H<ChatPageMessage>,
  card: string,
  notes: string,
  media: MediaPolicy,
) => {
  const prose = render(notes, media);
  return h.section
    .class(cn("flex flex-col gap-2 border-t border-border pt-4"))
    .attr("aria-label", "Creator notes")
    .children(
      h.h3
        .class(cn("text-xs font-medium tracking-wide text-muted-foreground uppercase"))
        .children("Creator notes"),
      Prose(h, prose, "min-w-0 text-sm"),
      prose.blocked && BlockedMedia(h, card, "External media in these notes was blocked."),
    );
};

/** The right column of a chat: the character's portrait, tags, creator notes and what is linked to it, over the chat when `open` on narrow screens. */
export const CharacterPanel = (
  h: Html.H<ChatPageMessage>,
  options: {
    readonly card: string;
    readonly owner: Owner;
    readonly chat: string | undefined;
    readonly chatWorld: string;
    readonly character: Character | undefined;
    readonly messages: number;
    readonly open: boolean;
    readonly media: MediaPolicy;
  },
) =>
  h.aside
    .class(
      cn(
        glass,
        "flex-col overflow-hidden xl:static xl:flex xl:w-[21rem] xl:shrink-0",
        options.open
          ? "fixed inset-0 z-30 flex max-xl:bg-background max-sm:rounded-none max-sm:border-0 max-sm:pt-[env(safe-area-inset-top)] max-sm:pb-[env(safe-area-inset-bottom)] sm:inset-2 sm:left-auto sm:w-[23rem]"
          : "hidden",
      ),
    )
    .attr("aria-label", "Character")
    .children(
      h.header
        .class(
          cn(
            "flex h-14 shrink-0 items-center justify-between border-b border-border px-4 xl:hidden",
          ),
        )
        .children(
          h.span
            .class(cn("truncate font-serif text-lg"))
            .children(options.character?.name ?? options.card),
          h.button
            .class(
              cn(
                "flex size-10 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
              ),
            )
            .attrs({ type: "button", "aria-label": "Close" })
            .on("click", ChatPageMessage.ClickedAbout())
            .children(Icon(h, X, "size-4")),
        ),
      h.div.class(cn("flex flex-1 flex-col gap-4 overflow-y-auto p-4")).children(
        h.button
          .class(
            cn(
              "group/portrait relative mx-auto aspect-[2/3] h-[45dvh] shrink-0 cursor-zoom-in overflow-hidden rounded-lg bg-muted bg-cover bg-top bg-(image:--picture) text-left shadow-2xl shadow-black/50 xl:h-auto xl:w-full",
            ),
          )
          .style({ "--picture": `url("${portraitUrl(options.card)}")` })
          .attrs({
            type: "button",
            "aria-label": `View full image of ${options.character?.name ?? options.card}`,
            title: "View full image",
          })
          .on(
            "click",
            ChatPageMessage.ClickedInspectImage({
              state: {
                items: [
                  {
                    src: pictureUrl(options.card),
                    preview: portraitUrl(options.card),
                    title: options.character?.name ?? options.card,
                    editHref: AppRoute.print(
                      AppRoute.Character({ params: { card: options.card } }),
                    ),
                  },
                ],
                index: 0,
              },
            }),
          )
          .children(
            h.span
              .class(
                cn(
                  "pointer-events-none absolute top-3 right-3 flex size-8 items-center justify-center rounded-full bg-black/55 text-foreground opacity-75 backdrop-blur-xs transition-opacity pointer-fine:opacity-0 pointer-fine:group-hover/portrait:opacity-100",
                ),
              )
              .children(Icon(h, Maximize2, "size-4")),
            h.div
              .class(
                cn(
                  "absolute inset-x-0 bottom-0 bg-linear-to-b from-transparent to-background/95 px-4 pt-16 pb-4",
                ),
              )
              .children(
                h.h2
                  .class(cn("line-clamp-2 break-words font-serif text-2xl"))
                  .children(options.character?.name ?? options.card),
              ),
          ),
        h.div.class(cn("grid grid-cols-2 gap-2")).children(
          h.a
            .class(
              cn(
                "inline-flex h-9 shrink-0 items-center justify-center gap-1.5 rounded-md border border-border px-2 text-sm transition-colors hover:bg-accent",
              ),
            )
            .attr("href", AppRoute.print(AppRoute.Character({ params: { card: options.card } })))
            .children(Icon(h, Pencil, "size-3.5"), "Edit"),
          h.a
            .class(
              cn(
                "inline-flex h-9 shrink-0 items-center justify-center gap-1.5 rounded-md border border-border px-2 text-sm transition-colors hover:bg-accent",
              ),
            )
            .attr("href", assistantUrl(options.card, { chat: options.chat }))
            .children(Icon(h, WandSparkles, "size-3.5 text-primary"), "Assistant"),
        ),
        options.character !== undefined &&
          options.character.tags.length > 0 &&
          h.div
            .class(cn("flex flex-wrap gap-1.5"))
            .children(
              ...options.character.tags.map((tag) =>
                h.span
                  .class(cn("rounded-full bg-muted px-2.5 py-0.5 text-xs text-muted-foreground"))
                  .children(tag),
              ),
            ),
        options.character !== undefined &&
          options.character.creator_notes.trim() !== "" &&
          CreatorNotes(h, options.card, options.character.creator_notes, options.media),
        options.character !== undefined &&
          options.character.description.trim() !== "" &&
          Prose(
            h,
            render(options.character.description, options.media, "char-desc"),
            "min-w-0 border-t border-border pt-4 text-sm text-muted-foreground",
          ),
        h.div.class(cn("mt-1 flex flex-col gap-2.5 border-t border-border pt-4")).children(
          Row(h, "Messages", String(options.messages)),
          h.div.class(cn("flex items-center justify-between gap-4 text-sm")).children(
            h.span.class(cn("text-muted-foreground")).children("Character lorebook"),
            options.character?.world
              ? h.a
                  .class(cn("truncate text-primary hover:underline"))
                  .attr(
                    "href",
                    AppRoute.print(AppRoute.Worlds({ search: { name: options.character.world } })),
                  )
                  .children(options.character.world)
              : h.span.class(cn("truncate text-muted-foreground")).children("None"),
          ),
          options.chat !== undefined &&
            ChatWorldPicker(h, {
              key: `chat-world-${options.chat}`,
              props: {
                owner: options.owner,
                chat: options.chat,
                current: options.chatWorld,
              },
            }),
        ),
        ChatQuickReplySets(h, {
          props: {
            card: options.card,
            ...(options.chat === undefined ? {} : { chat: options.chat }),
          },
        }),
      ),
    );
