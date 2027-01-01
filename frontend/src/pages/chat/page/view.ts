import { AsyncResult } from "effect/reactivity";
import { RefreshCw, Sparkles } from "lucide";
import type { Display_Unallowed, Personas_Shown } from "../../../api/generated.ts";
import { Lightbox, lightboxKey } from "../../../components/lightbox/Lightbox.ts";
import { cn } from "../../../components/ui/cn.ts";
import { glass } from "../../../components/ui/glass.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import type { Group } from "../../../queries/characters/ListGroups.ts";
import type { Character } from "../../../queries/characters/ReadCharacter.ts";
import { byOwner, type Owner } from "../../../queries/chats/Owner.ts";
import { policyOf } from "../../../queries/settings/media/ReadExternalMedia.ts";
import { orUndefined } from "../../../queries/tags.ts";
import { AppRoute } from "../../../routes.ts";
import { ChatSearchBar } from "../../search/ChatSearchBar.ts";
import { ChatPageMessage } from "../actions.ts";
import { PictureRow } from "../extensions/caption/PictureRow.ts";
import { Sprite } from "../extensions/expressions/Sprite.ts";
import { QuickReplyBar } from "../extensions/quickReplies/QuickReplyBar.ts";
import type { Controls, Shown } from "../messages/controls/Controls.ts";
import { type ChatPage as Page, parentChatOf } from "../messages/Message.ts";
import { MessageList } from "../messages/MessageView.ts";
import { replying, shownMessages, streaming, withRemote } from "../messages/reply/Pending.ts";
import { CacheBreakBanner, UndoBar } from "../messages/UndoBar.ts";
import { lockedPersona, personaFor, userNameOf } from "../persona/Persona.ts";
import { offering, Running } from "../script/composing.ts";
import { Composer, Header, NoChats } from "./ChatFrame.ts";
import {
  activeDeleting,
  activeEditing,
  ChatPageDef,
  type ChatPageModel,
  chatName,
  swipingNow,
} from "./def.ts";
import { ChatBackground } from "./menu/BackgroundPicker.ts";
import { BackupPicker } from "./menu/BackupPicker.ts";
import { lockedBackground } from "./menu/background.ts";
import { ChatMenu } from "./menu/ChatMenu.ts";
import { castOf, type Member, MemberStrip } from "./panels/MembersPanel.ts";
import { SidePanel } from "./panels/SidePanel.ts";

const controlsOf = (
  model: ChatPageModel,
  page: Page | undefined,
  card: string | undefined,
  chat: string | undefined,
  deleting: ChatPageModel["deleting"],
  swiping: boolean,
): Controls => ({
  busy: replying(model.reply, page) || deleting !== null || swiping,
  last: (page?.total ?? 0) - 1,
  editing: activeEditing(model.editing, chat),
  forks: card !== undefined,
  more: model.more,
  source: model.source,
  open:
    card === undefined || chat === undefined || page === undefined
      ? null
      : { card, chat, revision: page.revision },
});

type ViewH = Parameters<Parameters<typeof ChatPageDef.fragment>[0]>[0];

/** Who the chat is with: its name, the name it speaks under, the portrait its messages fall back on, and a group's cast. */
interface Who {
  readonly name: string;
  readonly chatName: string;
  readonly portrait: string | undefined;
  readonly pictures: ReadonlyArray<string>;
  readonly character: Character | undefined;
  readonly group: Group | undefined;
  readonly cast: ReadonlyArray<Member>;
}

const whoOf = (h: ViewH): Who => {
  const owner = h.props.owner;
  const character = orUndefined(h.queries.character);
  const group = orUndefined(h.queries.group);
  const cast = castOf(
    group,
    AsyncResult.getOrElse(h.queries.characters, () => []),
  );
  return byOwner<Who>(owner, {
    card: (card) => ({
      name: character?.name ?? card,
      chatName: character?.chatName ?? card,
      portrait: card,
      pictures: [card],
      character,
      group: undefined,
      cast,
    }),
    group: (id) => ({
      name: group?.name ?? id,
      chatName: group?.name ?? id,
      portrait: undefined,
      pictures: cast.map((member) => member.card),
      character: undefined,
      group,
      cast,
    }),
  });
};

/** The sprite for what the chat's last message sounds like, under the messages. */
const Expression = (h: ViewH, who: Who, chat: string | undefined, page: Page | undefined) =>
  who.portrait !== undefined &&
  chat !== undefined &&
  page !== undefined &&
  Sprite(h, { key: "sprite", props: { card: who.portrait, chat, revision: page.revision } });

/** The chat's quick replies, which fill the draft or send one straight away. */
const QuickReplies = (h: ViewH, who: Who, chat: string | undefined, draft: string) =>
  chat !== undefined &&
  QuickReplyBar(h, {
    props: { card: who.portrait, chat, draft },
    onEmit: {
      Pressed: ({ text }) => ChatPageMessage.UpdatedDraft({ text, caret: text.length }),
      RequestedSend: () => ChatPageMessage.SubmittedDraft(),
    },
  });

const RefreshError = (h: ViewH) =>
  h.div
    .class(
      cn(
        "mx-3 mt-2 flex flex-wrap items-center gap-2 rounded-lg border border-destructive/30 bg-destructive/10 px-3 py-2 text-xs text-foreground sm:mx-7",
      ),
    )
    .attr("role", "alert")
    .children(
      h.span.class(cn("min-w-0 flex-1 text-destructive")).children("Couldn't refresh this chat."),
      h.button
        .class(
          cn(
            "inline-flex h-7 shrink-0 items-center gap-1.5 rounded-md bg-muted px-2.5 text-xs font-medium text-foreground transition-colors hover:bg-accent",
          ),
        )
        .attr("type", "button")
        .on("click", ChatPageMessage.ClickedRetryLoad())
        .children(Icon(h, RefreshCw, "size-3"), "Retry"),
    );

const Body = (
  h: ViewH,
  chat: string | undefined,
  page: Page | undefined,
  shown: ReadonlyArray<Shown>,
  drawn: Parameters<typeof MessageList>[2],
) => {
  const failed = AsyncResult.isFailure(h.queries.page) || AsyncResult.isFailure(h.queries.chats);
  if (failed && page === undefined)
    return h.div
      .class(cn("m-auto flex flex-col items-center gap-3 px-4 text-center"))
      .attr("role", "alert")
      .children(
        h.p.class(cn("text-destructive")).children("This chat could not be read."),
        h.button
          .class(
            cn(
              "inline-flex h-9 items-center gap-2 rounded-md border border-border bg-muted px-4 text-sm font-medium text-foreground transition-colors hover:bg-accent",
            ),
          )
          .attr("type", "button")
          .on("click", ChatPageMessage.ClickedRetryLoad())
          .children(Icon(h, RefreshCw, "size-4"), "Try again"),
      );
  if (AsyncResult.isSuccess(h.queries.chats) && chat === undefined) return NoChats(h);
  return h.div
    .class(cn("contents"))
    .children(failed && RefreshError(h), MessageList(h, shown, drawn));
};

const UnallowedScripts = (h: ViewH, items: ReadonlyArray<Display_Unallowed>) =>
  items.length > 0 &&
  h.div
    .class(
      cn(
        "mx-3 mt-2 flex flex-wrap items-center gap-2 rounded-lg border border-primary/25 bg-primary/10 px-3 py-2 text-xs text-foreground sm:mx-7",
      ),
    )
    .attr("role", "status")
    .children(
      Icon(h, Sparkles, "size-4 shrink-0 text-primary"),
      h.span
        .class(cn("min-w-0 flex-1 text-muted-foreground"))
        .children(
          items
            .map(
              (item) =>
                `${item.kind === "preset" ? "Preset" : "Character"} "${item.name}" bundles ${item.count} display ${item.count === 1 ? "script" : "scripts"}`,
            )
            .join(" - "),
        ),
      ...items.map((item) =>
        h.button
          .class(
            cn(
              "inline-flex h-7 shrink-0 items-center rounded-md bg-primary px-2.5 text-xs font-semibold text-primary-foreground transition-colors hover:bg-primary/90",
            ),
          )
          .attr("type", "button")
          .on(
            "click",
            ChatPageMessage.ClickedAllowScripts({
              kind: item.kind,
              api: item.api ?? null,
              name: item.name,
            }),
          )
          .children(`Enable for ${item.name}`),
      ),
    );

/** The chat's display scripts, with the names its macros fill in. */
const displayOf = (h: ViewH, who: Who, persona: Personas_Shown | undefined) => ({
  scripts: orUndefined(h.queries.display)?.scripts ?? [],
  char: who.chatName,
  user: userNameOf(persona),
});

type Writing = Pick<Parameters<typeof Composer>[1], "persona" | "impersonating">;

/**
 * What the composer offers besides the box: the chat to lock a persona to, and
 * whether a turn can be written into the draft. A group's chat offers neither,
 * since no route locks its persona and the server impersonates in no group.
 */
const writtenIn = (
  owner: Owner,
  chat: string | undefined,
  locked: string | null,
  impersonating: boolean,
): Writing =>
  byOwner<Writing>(owner, {
    card: (card) => ({
      persona: chat === undefined ? undefined : { card, chat, locked },
      impersonating,
    }),
    group: () => ({ persona: undefined, impersonating: null }),
  });

const Backups = (h: ViewH, restoring: boolean, card: string | undefined) =>
  restoring &&
  card !== undefined &&
  BackupPicker(h, {
    key: "backups",
    props: { card },
    onEmit: {
      RequestedClose: () => ChatPageMessage.ClosedBackups(),
      RestoredChat: ({ chat }) => ChatPageMessage.RestoredBackupChat({ chat }),
    },
  });

const olderCount = (page: Page | undefined, earlier: ChatPageModel["earlier"]) => {
  if (page === undefined) return 0;
  const freshStart =
    earlier !== null && earlier.revision === page.revision ? earlier.start : page.start;
  return Math.min(page.start, freshStart);
};

const Notices = (h: ViewH, model: ChatPageModel, deleting: ChatPageModel["deleting"]) => [
  deleting !== null && UndoBar(h, deleting.from),
  model.cacheBreak !== null && CacheBreakBanner(h, model.cacheBreak),
  model.notice !== "" &&
    h.p
      .class(
        cn("mx-2 mb-2 rounded-md bg-destructive/15 px-3 py-2 text-sm text-destructive sm:mx-5"),
      )
      .attr("role", "alert")
      .children(model.notice),
];

const Viewer = (h: ViewH, lightbox: ChatPageModel["lightbox"]) =>
  lightbox !== null &&
  Lightbox(h, {
    key: lightboxKey(lightbox),
    props: { items: lightbox.items, index: lightbox.index },
    onEmit: {
      Closed: () => ChatPageMessage.ClosedLightbox(),
      RequestedIndex: ({ index }) =>
        ChatPageMessage.ClickedInspectImage({ state: { items: lightbox.items, index } }),
    },
  });

const lookOf = (h: ViewH) => {
  const settings = orUndefined(h.queries.look);
  return {
    look: settings?.look ?? ("theme" as const),
    showThinking: settings?.show_thinking ?? true,
    showInternalStates: settings?.show_internal_states ?? true,
    showCost: settings?.show_cost ?? false,
  };
};

export const view = ChatPageDef.fragment((h, model: ChatPageModel) => {
  const chats = AsyncResult.getOrElse(h.queries.chats, () => []);
  const chat = chatName(h.props.chat, chats);
  const page = orUndefined(h.queries.page);
  const who = whoOf(h);
  const total = page?.total ?? 0;
  const deleting = activeDeleting(model.deleting, chat);
  const swiping = swipingNow(model.swiping, chat, page);
  const busy = replying(model.reply, page);
  const remote = busy ? null : (orUndefined(h.queries.remote) ?? null);
  const shown = withRemote(shownMessages(page, model.reply, deleting, model.earlier), page, remote);
  const older = olderCount(page, model.earlier);
  const ready = page !== undefined && deleting === null && !swiping;
  const locked = lockedPersona(page?.header);
  const persona = personaFor(orUndefined(h.queries.personas), locked);
  const background = lockedBackground(page?.header);
  const card = byOwner<string | undefined>(h.props.owner, {
    card: (card) => card,
    group: () => undefined,
  });
  const media = { policy: policyOf(orUndefined(h.queries.media), card), card };
  const auto =
    who.portrait === undefined ? streaming(model.reply) && model.reply?.auto === true : null;
  const display = displayOf(h, who, persona);
  const unallowed = orUndefined(h.queries.display)?.unallowed ?? [];
  const { look, showThinking, showInternalStates, showCost } = lookOf(h);
  const totalCost = typeof page?.total_cost === "number" ? page.total_cost : undefined;
  const controls = controlsOf(model, page, card, chat, deleting, swiping);
  return h.div.class(cn("flex min-w-0 flex-1 gap-3")).children(
    ...(card === undefined
      ? []
      : ChatBackground(h, { card, chat, locked: background, picking: model.picking })),
    h.main
      .class(
        cn(
          glass,
          "relative flex min-w-0 flex-1 flex-col overflow-hidden max-md:rounded-none max-md:border-0",
        ),
      )
      .children(
        Header(h, {
          pictures: who.pictures,
          name: who.name,
          edit: AppRoute.print(
            byOwner<AppRoute>(h.props.owner, {
              card: (card) => AppRoute.Character({ params: { card } }),
              group: (group) => AppRoute.Group({ params: { group } }),
            }),
          ),
          chat,
          chats,
          parentChat: parentChatOf(page?.header),
          total,
          totalCost,
          showCost,
          history: model.history,
          searching: model.searching,
          inspecting: model.inspecting,
          noting: model.noting,
          about: model.about,
          renaming: model.renaming,
          menu: model.menu,
          summarizing: model.summarizing,
          auto,
        }),
        model.searching &&
          chat !== undefined &&
          ChatSearchBar(h, {
            key: "chat-search",
            props: { owner: h.props.owner, chat },
            onEmit: { RequestedClose: () => ChatPageMessage.ClosedSearch() },
          }),
        UnallowedScripts(h, unallowed),
        Body(h, chat, page, shown, {
          portrait: who.portrait,
          controls,
          persona,
          media,
          display,
          showThinking,
          showInternalStates,
          showCost,
          at: h.props.at,
          older,
          loadingEarlier: model.loadingEarlier,
          replyKey:
            model.reply !== null && streaming(model.reply)
              ? `${model.reply.from}:${model.reply.base}`
              : null,
        }),
        ...Notices(h, model, deleting),
        Expression(h, who, chat, page),
        who.group !== undefined && MemberStrip(h, who.cast, ready && !busy),
        QuickReplies(h, who, chat, model.draft),
        PictureRow(h, model.picture, busy),
        Composer(h, {
          ...writtenIn(h.props.owner, chat, locked, model.impersonating),
          name: who.chatName,
          draft: model.draft,
          reply: model.reply,
          elsewhere: remote !== null,
          ready,
          owner: h.props.owner,
          chat,
          offer: offering(model, h.queries.commands),
          picked: model.picked,
          placed: model.placed,
          tray: model.tray,
        }),
        Running(h, model, h.props.owner, chat),
        ChatMenu(h, {
          card,
          chat,
          open: model.menu,
          inspecting: model.inspecting,
          noting: model.noting,
          summarizing: model.summarizing,
          about: model.about,
          confirmingDelete: model.confirmingChatDelete,
          auto,
          look,
          showThinking,
          showInternalStates,
          showCost,
        }),
      ),
    SidePanel(h, {
      card: who.portrait,
      owner: h.props.owner,
      ownerName: who.name,
      chat,
      chats,
      page,
      character: who.character,
      group: who.group,
      cast: who.cast,
      messages: total,
      history: model.history,
      inspecting: model.inspecting,
      noting: model.noting,
      summarizing: model.summarizing,
      about: model.about,
      ready: ready && !busy,
      busy: controls.busy,
      prompt: h.queries.prompt,
      media: media.policy,
    }),
    Viewer(h, model.lightbox),
    Backups(h, model.restoring, card),
  );
});
