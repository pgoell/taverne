import type { Html } from "@effect/ui/html";
import { MicOff, Pencil, WandSparkles, X } from "lucide";
import type { Characters_Entry } from "../../../../api/generated.ts";
import { pictureUrl, portraitUrl, thumbnailUrl } from "../../../../api/Taverne.ts";
import type { LightboxItem } from "../../../../components/lightbox/Lightbox.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { glass } from "../../../../components/ui/glass.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import type { Group } from "../../../../queries/characters/ListGroups.ts";
import { type Owner, stemOf } from "../../../../queries/chats/Owner.ts";
import { AppRoute, assistantUrl } from "../../../../routes.ts";
import { ChatWorldPicker } from "../../../worlds/ChatWorldPicker.ts";
import { ChatPageMessage } from "../../actions.ts";

/** One member of a group as the chat shows them. */
export interface Member {
  /** The card file the group names the member by, which a reply asks them with. */
  readonly file: string;
  readonly card: string;
  readonly name: string;
  readonly muted: boolean;
}

/** The members of `group` in its order, named from their cards once those are read. */
export const castOf = (
  group: Group | undefined,
  characters: ReadonlyArray<Characters_Entry>,
): ReadonlyArray<Member> =>
  (group?.members ?? []).map((file) => {
    const card = stemOf(file);
    return {
      file,
      card,
      name: characters.find((character) => character.stem === card)?.name ?? card,
      muted: group?.muted.includes(file) ?? false,
    };
  });

const strategyNames: Record<Group["strategy"], string> = {
  natural: "Natural order",
  list: "List order",
  manual: "Only who you pick",
  pooled: "Pooled",
};

/**
 * The members above the composer on a phone or a narrow window, where the
 * panel is hidden: tapping one has them answer next.
 */
export const MemberStrip = (
  h: Html.H<ChatPageMessage>,
  cast: ReadonlyArray<Member>,
  ready: boolean,
) =>
  h.div
    .class(
      cn(
        "mx-2 mb-1.5 flex items-center gap-2 overflow-x-auto px-1 pt-1 scrollbar-none sm:mx-5 xl:hidden",
      ),
    )
    .attr("aria-label", "Ask a member")
    .children(
      ...cast.map((member) =>
        h.button
          .class(
            cn(
              "flex min-h-9 shrink-0 items-center gap-1.5 rounded-full border border-border bg-black/20 py-1.5 pr-3 pl-1.5 text-xs transition-colors hover:border-primary/60 hover:bg-accent disabled:opacity-40",
              member.muted && "opacity-60",
            ),
          )
          .attrs({ type: "button", title: `Ask ${member.name} to answer` })
          .disabled(!ready)
          .on("click", ChatPageMessage.ClickedMember({ member: member.file }))
          .children(
            h.img
              .class(cn("size-6 rounded-full object-cover object-top"))
              .attrs({ src: thumbnailUrl(member.card), alt: "" }),
            member.name,
          ),
      ),
    );

const castGallery = (cast: ReadonlyArray<Member>): ReadonlyArray<LightboxItem> =>
  cast.map((member) => ({
    src: pictureUrl(member.card),
    preview: portraitUrl(member.card),
    title: member.name,
    editHref: AppRoute.print(AppRoute.Character({ params: { card: member.card } })),
  }));

const MemberRow = (
  h: Html.H<ChatPageMessage>,
  member: Member,
  index: number,
  gallery: ReadonlyArray<LightboxItem>,
  ready: boolean,
) =>
  h.li.class(cn("flex items-center gap-3")).children(
    h.button
      .class(
        cn(
          "size-11 shrink-0 cursor-zoom-in overflow-hidden rounded-full ring-2 ring-border transition hover:ring-primary/60",
          member.muted && "opacity-50 grayscale",
        ),
      )
      .attrs({
        type: "button",
        "aria-label": `View image of ${member.name}`,
        title: `View image of ${member.name}`,
      })
      .on("click", ChatPageMessage.ClickedInspectImage({ state: { items: gallery, index } }))
      .children(
        h.img
          .class(cn("size-full object-cover object-top"))
          .attrs({ loading: "lazy", decoding: "async", src: thumbnailUrl(member.card), alt: "" }),
      ),
    h.div
      .class(cn("min-w-0 flex-1"))
      .children(
        h.div.class(cn("truncate font-semibold")).children(member.name),
        member.muted &&
          h.div
            .class(cn("flex items-center gap-1 text-xs text-muted-foreground"))
            .children(Icon(h, MicOff, "size-3"), "Muted"),
      ),
    h.button
      .class(
        cn(
          "inline-flex h-9 items-center rounded-md border border-border px-3 text-xs transition-colors hover:border-primary/60 hover:bg-accent disabled:opacity-40 sm:h-7 sm:px-2.5",
        ),
      )
      .attrs({ type: "button", "aria-label": `Ask ${member.name} to answer` })
      .disabled(!ready)
      .on("click", ChatPageMessage.ClickedMember({ member: member.file }))
      .children("Speak"),
  );

/**
 * The right column of a group's chat: its members, who speaks next on a
 * click, and how it picks; over the chat when `open` on narrow screens.
 */
export const MembersPanel = (
  h: Html.H<ChatPageMessage>,
  options: {
    readonly group: Group;
    readonly owner: Owner;
    readonly chat: string | undefined;
    readonly chatWorld: string;
    readonly cast: ReadonlyArray<Member>;
    readonly messages: number;
    readonly ready: boolean;
    readonly open: boolean;
  },
) => {
  const gallery = castGallery(options.cast);
  return h.aside
    .class(
      cn(
        glass,
        "flex-col overflow-hidden xl:static xl:flex xl:w-[21rem] xl:shrink-0",
        options.open
          ? "fixed inset-0 z-30 flex max-xl:bg-background max-sm:rounded-none max-sm:border-0 max-sm:pt-[env(safe-area-inset-top)] max-sm:pb-[env(safe-area-inset-bottom)] sm:inset-2 sm:left-auto sm:w-[23rem]"
          : "hidden",
      ),
    )
    .attr("aria-label", "Group")
    .children(
      h.header
        .class(
          cn(
            "flex h-14 shrink-0 items-center justify-between border-b border-border px-4 xl:hidden",
          ),
        )
        .children(
          h.span.class(cn("truncate font-serif text-lg")).children(options.group.name),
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
        h.div
          .class(
            cn(
              "grid aspect-[3/2] w-full shrink-0 gap-1 overflow-hidden rounded-lg",
              options.cast.length <= 1
                ? "grid-cols-1"
                : options.cast.length === 2
                  ? "grid-cols-2"
                  : "grid-cols-3",
            ),
          )
          .children(
            ...options.cast.slice(0, 3).map((member, index) =>
              h.button
                .class(cn("cursor-zoom-in bg-muted bg-cover bg-top bg-(image:--picture)"))
                .style({ "--picture": `url("${portraitUrl(member.card)}")` })
                .attrs({
                  type: "button",
                  "aria-label": `View image of ${member.name}`,
                  title: `View image of ${member.name}`,
                })
                .on(
                  "click",
                  ChatPageMessage.ClickedInspectImage({ state: { items: gallery, index } }),
                ),
            ),
          ),
        h.div.class(cn("flex items-start justify-between gap-2")).children(
          h.div
            .class(cn("min-w-0"))
            .children(
              h.h2
                .class(cn("line-clamp-2 break-words font-serif text-2xl"))
                .children(options.group.name),
              h.p
                .class(cn("text-xs text-muted-foreground"))
                .children(
                  `${options.cast.length} members - ${options.messages} messages - ${strategyNames[options.group.strategy]}`,
                ),
            ),
          h.div.class(cn("flex shrink-0 items-center gap-1")).children(
            h.a
              .class(
                cn(
                  "flex size-8 shrink-0 items-center justify-center rounded-md text-primary transition-colors hover:bg-accent",
                ),
              )
              .attrs({
                href: assistantUrl(undefined, { group: options.group.id, chat: options.chat }),
                "aria-label": "Open assistant for this group",
                title: "Assistant",
              })
              .children(Icon(h, WandSparkles, "size-4")),
            h.a
              .class(
                cn(
                  "flex size-8 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
                ),
              )
              .attrs({
                href: AppRoute.print(AppRoute.Group({ params: { group: options.group.id } })),
                "aria-label": "Edit group",
                title: "Edit group",
              })
              .children(Icon(h, Pencil, "size-4")),
          ),
        ),
        h.ul
          .class(cn("flex flex-col gap-3 border-t border-border pt-4"))
          .children(
            ...options.cast.map((member, index) =>
              MemberRow(h, member, index, gallery, options.ready),
            ),
          ),
        options.chat !== undefined &&
          h.div.class(cn("border-t border-border pt-4")).children(
            ChatWorldPicker(h, {
              key: `group-chat-world-${options.chat}`,
              props: {
                owner: options.owner,
                chat: options.chat,
                current: options.chatWorld,
              },
            }),
          ),
      ),
    );
};
