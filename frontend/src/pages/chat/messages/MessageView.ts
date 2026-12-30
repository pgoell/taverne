import type { Html } from "@effect/ui/html";
import { Equal } from "effect";
import { Brain, ChevronRight, EyeOff } from "lucide";
import type { Personas_Shown } from "../../../api/generated.ts";
import { pictureUrl, portraitUrl, thumbnailUrl } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import type { ChatMedia, MediaPolicy } from "../../../queries/settings/media/ReadExternalMedia.ts";
import { AppRoute } from "../../../routes.ts";
import { ChatPageMessage } from "../actions.ts";
import { Pictures } from "../extensions/images/pictures.ts";
import { AutoTranslate } from "../extensions/translate/AutoTranslate.ts";
import { initialsOf, PersonaFace, userPicture } from "../persona/Persona.ts";
import {
  actionable,
  type Controls,
  Editor,
  type Shown,
  Swipes,
  Toolbar,
  TouchSwipe,
} from "./Controls.ts";
import {
  authorOf,
  type Message,
  sentAt,
  shownReasoning,
  shownText,
  usageBadge,
} from "./Message.ts";
import { Prose, render } from "./prose/Prose.ts";
import { closeInternalStates } from "./prose/repair/repair.ts";
import { type Display, depthsOf, display, type Placement } from "./prose/scripts/display.ts";
import {
  collapseInternalStateMarkup,
  foldTrackers,
  stripInternalStates,
} from "./prose/scripts/trackers.ts";
import { messageAttribute, ScrollToEnd, ScrollToMessage } from "./scroll/scroll.ts";
import { BlockedMedia, EarlierBar, ForkLinks, SourceView } from "./UndoBar.ts";

type H = Html.H<ChatPageMessage>;

/** What every message of a chat is drawn with, besides the message itself. */
interface Drawn {
  /** The card a message falls back on for its portrait, nothing in a group. */
  readonly portrait: string | undefined;
  readonly controls: Controls;
  /** Who the reader writes as, for the face on their own messages. */
  readonly persona: Personas_Shown | undefined;
  /** Whether a message loads pictures, sound and video from another origin. */
  readonly media: ChatMedia;
  /** The regex scripts that change how a message is shown. */
  readonly display: Display;
  /** Whether model reasoning blocks appear on messages. */
  readonly showThinking: boolean;
  /** Whether `<internal_states>` tracker blocks appear on messages. */
  readonly showInternalStates: boolean;
  /**
   * How many shown messages are newer than this one, as SillyTavern counts
   * the depth display scripts read: hidden ones left out, and none for a
   * hidden message itself.
   */
  readonly depth?: number | undefined;
}

/** `text` of the message at `index` as the chat's display scripts show it at `placement`. */
const shownAs = (text: string, options: Drawn, placement: Placement, char = options.display.char) =>
  display(text, { ...options.display, char }, { placement, depth: options.depth });

/**
 * Formats a character message through display scripts and Markdown tracker
 * folding: if display scripts already transform the raw text (e.g. a preset
 * script targeting Markdown trackers), they run first; otherwise Markdown
 * trackers fold into `<internal_states>` first so scripts targeting that tag
 * style them too. Internal state `<details>` start closed by default and are
 * omitted when the user turns internal states off.
 */
const formattedCharacter = (
  text: string,
  options: Drawn,
  char: string,
  streaming: boolean,
): string => {
  const prepared = closeInternalStates(text, streaming);
  if (!options.showInternalStates) {
    const cleaned = stripInternalStates(foldTrackers(prepared, streaming));
    return shownAs(cleaned, options, 2, char);
  }
  const normalized = collapseInternalStateMarkup(prepared);
  const afterDisplay = shownAs(normalized, options, 2, char);
  if (afterDisplay !== normalized)
    return collapseInternalStateMarkup(foldTrackers(afterDisplay, streaming));
  return collapseInternalStateMarkup(
    shownAs(foldTrackers(normalized, streaming), options, 2, char),
  );
};

const pill = cn("rounded-full bg-muted px-2 py-0.5 text-[11px] text-muted-foreground");

const Avatar = (h: H, card: string, name: string) =>
  h.button
    .class(
      cn(
        "size-8 shrink-0 cursor-zoom-in overflow-hidden rounded-full ring-2 ring-border transition hover:ring-primary/60 sm:size-[38px]",
      ),
    )
    .attrs({
      type: "button",
      "aria-label": `View image of ${name}`,
      title: `View image of ${name}`,
    })
    .on(
      "click",
      ChatPageMessage.ClickedInspectImage({
        state: {
          items: [
            {
              src: pictureUrl(card),
              preview: portraitUrl(card),
              title: name,
              editHref: AppRoute.print(AppRoute.Character({ params: { card } })),
            },
          ],
          index: 0,
        },
      }),
    )
    .children(
      h.img
        .class(cn("size-full object-cover"))
        .attrs({ loading: "lazy", decoding: "async", src: thumbnailUrl(card), alt: "" }),
    );

const Reasoning = (h: H, shown: Shown, options: Drawn) => {
  const { message, streaming } = shown;
  const reasoning = shownAs(shownReasoning(message), options, 6, message.name);
  if (reasoning === "") return undefined;
  const waitingForProse = streaming && shownText(message) === "";
  if (!options.showThinking) {
    if (!waitingForProse) return undefined;
    return h.div
      .class(
        cn(
          "mb-2 inline-flex items-center gap-1.5 text-xs text-muted-foreground animate-pulse select-none",
        ),
      )
      .attr("role", "status")
      .children(Icon(h, Brain, "size-3.5"), "Thinking…");
  }
  const seconds = Math.round((message.extra?.reasoning_duration ?? 0) / 1000);
  const label = waitingForProse
    ? "Thinking…"
    : seconds > 0
      ? `Thought for ${seconds}s`
      : "Thoughts";
  return h.details
    .class(cn("group/think mb-2.5 text-xs"))
    .children(
      h.summary
        .class(
          cn(
            "inline-flex cursor-pointer list-none items-center gap-1.5 py-0.5 text-muted-foreground transition-colors select-none hover:text-foreground [&::-webkit-details-marker]:hidden",
          ),
        )
        .children(
          Icon(
            h,
            ChevronRight,
            "size-3.5 shrink-0 transition-transform group-open/think:rotate-90",
          ),
          Icon(h, Brain, cn("size-3.5 shrink-0", waitingForProse && "animate-pulse")),
          h.span.children(label),
        ),
      Prose(
        h,
        render(reasoning, options.media.policy, `m-${shown.index}-r`, waitingForProse),
        "mt-1.5 border-l border-border pl-3 text-[13px] leading-relaxed text-muted-foreground",
      ),
    );
};

const Caret = (h: H) =>
  h.span
    .class(cn("ml-0.5 inline-block h-4 w-2 animate-pulse rounded-[1px] bg-primary align-[-2px]"))
    .attr("aria-hidden", "true");

const HiddenPill = (h: H) =>
  h.span
    .class(cn(pill, "inline-flex items-center gap-1"))
    .attr("title", "Kept out of the prompt")
    .children(Icon(h, EyeOff, "size-3"), "hidden");

const editingText = (shown: Shown, controls: Controls) =>
  controls.editing !== null && controls.editing.index === shown.index
    ? controls.editing.text
    : undefined;

const Initials = (h: H, name: string, className: string) =>
  h.div
    .class(
      cn(
        "flex size-8 shrink-0 items-center justify-center rounded-full text-xs font-semibold ring-2 ring-border sm:size-[38px] sm:text-sm",
        className,
      ),
    )
    .attr("aria-hidden", "true")
    .children(initialsOf(name));

/** Under the latest character card (or one with swipes): actions from the left, swipes on the right. */
const Footer = (h: H, shown: Shown, controls: Controls, inHeader: boolean) => {
  const actions = !inHeader && actionable(shown, controls);
  const swipes = Swipes(h, shown, controls);
  if (!actions && swipes === undefined) return undefined;
  return h.footer
    .class(cn("mt-1.5 flex items-center gap-2"))
    .children(
      h.div
        .class(cn("min-w-0 flex-1"))
        .children(actions && Toolbar(h, shown, controls, "justify-start")),
      swipes,
    );
};

const swipeMount = (shown: Shown, controls: Controls) =>
  TouchSwipe({
    enabled: shown.index === controls.last && actionable(shown, controls),
    index: shown.index,
    at: shown.message.swipe_id ?? 0,
    count: shown.message.swipes?.length ?? 1,
  });

const characterRowClass = (streaming: boolean) =>
  cn("group flex flex-col", streaming && "[overflow-anchor:none]");

const CharacterHeader = (
  h: H,
  shown: Shown,
  controls: Controls,
  card: string | undefined,
  actionsInHeader: boolean,
) => {
  const { message } = shown;
  const hidden = message.is_system === true;
  const badge = usageBadge(message);
  const time = sentAt(message);
  return h.header.class(cn("mb-1.5 flex items-center gap-2.5 sm:mb-2")).children(
    card === undefined ? Initials(h, message.name, "bg-muted") : Avatar(h, card, message.name),
    h.div.class(cn("min-w-0 flex-1")).children(
      h.div
        .class(cn("flex flex-wrap items-center gap-2 text-sm font-semibold sm:text-[15px]"))
        .children(
          h.span.class(cn("min-w-0 wrap-anywhere")).children(message.name),
          hidden && HiddenPill(h),
        ),
      h.div
        .class(
          cn(
            "flex flex-wrap items-center gap-x-1.5 text-[11.5px] text-muted-foreground tabular-nums sm:text-xs",
          ),
        )
        .attrs(badge === undefined ? {} : { title: badge.title })
        .children(
          h.span.children(time === "" ? `#${shown.index}` : `#${shown.index} · ${time}`),
          badge?.cacheLabel !== undefined && h.span.attr("aria-hidden", "true").children("·"),
          badge?.cacheLabel !== undefined &&
            h.span
              .class(cn(badge.cached ? "font-medium text-positive/85" : "text-muted-foreground"))
              .children(badge.cacheLabel),
        ),
    ),
    actionsInHeader && Toolbar(h, shown, controls, "shrink-0 justify-end", true),
  );
};

const CharacterMessage = (h: H, shown: Shown, options: Drawn) => {
  const { controls, media } = options;
  const { message, streaming } = shown;
  const card = authorOf(message) ?? options.portrait;
  const text = shownText(message);
  const formatted = formattedCharacter(text, options, message.name, streaming);
  const prose = render(formatted, media.policy, `m-${shown.index}`, streaming);
  const edited = editingText(shown, controls);
  const hidden = message.is_system === true;
  const rich = prose.rich;
  const actionsInHeader = shown.index < controls.last && actionable(shown, controls);
  return h.article
    .class(characterRowClass(streaming))
    .attr(messageAttribute, String(shown.index))
    .children(
      CharacterHeader(h, shown, controls, card, actionsInHeader),
      h.div
        .class(
          cn(
            "relative min-h-20 overflow-hidden rounded-2xl border border-border/80 bg-glass-strong p-3.5 transition-opacity sm:min-h-32 sm:rounded-xl sm:border-border sm:py-5 sm:pl-5",
            rich ? "sm:pr-5" : "sm:pr-52",
            hidden && "opacity-55",
          ),
        )
        .onMount(swipeMount(shown, controls))
        .children(
          card !== undefined &&
            h.div
              .class(
                cn(
                  "pointer-events-none absolute right-0 hidden bg-cover bg-[center_20%] bg-(image:--picture) sm:block",
                  rich
                    ? "mask-fade-corner top-0 h-52 w-64 opacity-20"
                    : "mask-fade-portrait top-0 h-full max-h-96 w-64 opacity-85",
                ),
              )
              .style({ "--picture": `url("${portraitUrl(card)}")` }),
          h.div
            .class(cn("relative"))
            .children(
              Reasoning(h, shown, options),
              Prose(
                h,
                prose,
                cn(
                  "text-[15px] leading-[1.68] sm:text-[15.5px]",
                  (text === "" || edited !== undefined) && "hidden",
                ),
              ),
              prose.blocked && edited === undefined && BlockedMedia(h, media.card),
              streaming && text === "" && Caret(h),
              edited !== undefined && Editor(h, edited),
              controls.source === shown.index &&
                edited === undefined &&
                SourceView(h, shown.index, message.mes, formatted),
              Pictures(h, message),
              ForkLinks(h, media.card, message),
            ),
        ),
      Footer(h, shown, controls, actionsInHeader),
    );
};

const UserMessage = (h: H, shown: Shown, options: Drawn) => {
  const { controls, persona, media } = options;
  const edited = editingText(shown, controls);
  const formatted = shownAs(shownText(shown.message), options, 1);
  const prose = render(formatted, media.policy, `m-${shown.index}`);
  const hidden = shown.message.is_system === true;
  const time = sentAt(shown.message);
  return h.article
    .class(
      cn(
        "group flex flex-row-reverse flex-wrap items-start gap-x-3 gap-y-1 self-end",
        edited === undefined ? "max-w-[88%] sm:max-w-[75%]" : "w-[94%] sm:w-[75%]",
      ),
    )
    .attr(messageAttribute, String(shown.index))
    .children(
      PersonaFace(h, {
        picture: userPicture(shown.message, persona),
        name: shown.message.name,
        className: "hidden size-[38px] text-sm sm:flex",
      }),
      h.div
        .class(
          cn(
            "min-w-0 flex-1 basis-40 rounded-2xl rounded-br-sm border border-primary/20 bg-primary/10 px-3.5 py-2.5 transition-opacity sm:basis-48 sm:rounded-xl sm:px-4 sm:py-3",
            hidden && "opacity-55",
          ),
        )
        .children(
          h.div
            .class(
              cn("mb-1 flex items-center gap-2 text-[11.5px] text-muted-foreground sm:text-xs"),
            )
            .children(
              h.span.class(cn("hidden sm:inline")).children(shown.message.name),
              time !== "" &&
                h.span.class(cn("hidden sm:inline")).attr("aria-hidden", "true").children("·"),
              time !== "" && h.span.class(cn("tabular-nums")).children(time),
              hidden && HiddenPill(h),
            ),
          Prose(h, prose, cn("text-[15px] sm:text-[15.5px]", edited !== undefined && "hidden")),
          prose.blocked && edited === undefined && BlockedMedia(h, media.card),
          edited !== undefined && Editor(h, edited),
          controls.source === shown.index &&
            edited === undefined &&
            SourceView(h, shown.index, shown.message.mes, formatted),
          Pictures(h, shown.message),
          ForkLinks(h, media.card, shown.message),
        ),
      actionable(shown, controls) &&
        h.div
          .class(cn("flex w-full justify-end sm:w-auto sm:self-center"))
          .children(Toolbar(h, shown, controls, "justify-end", true)),
    );
};

const SystemMessage = (h: H, shown: Shown, media: MediaPolicy) =>
  h.article
    .class(cn("mx-auto max-w-[80%] text-center text-sm text-muted-foreground"))
    .attr(messageAttribute, String(shown.index))
    .children(Prose(h, render(shownText(shown.message), media)));

/**
 * One message of the chat: a character's on an Echo card with its portrait,
 * the user's as a bubble with their persona's face. A group's message shows
 * the member who wrote it, any other `portrait`.
 */
const MessageView = (h: H, shown: Shown, options: Drawn) =>
  shown.message.extra?.type === "narrator"
    ? SystemMessage(h, shown, options.media.policy)
    : shown.message.is_user === true
      ? UserMessage(h, shown, options)
      : CharacterMessage(h, shown, options);

/** What a message not being edited sees while another one is: that one is, and nothing of its text. */
const elsewhere = { index: -1, text: "" };

/**
 * The edit one message sees: its own, or that some other message is being
 * edited, so typing into one message's editor draws no other message again.
 */
const editingOf = (editing: Controls["editing"], index: number): Controls["editing"] =>
  editing === null || editing.index === index ? editing : elsewhere;

/**
 * `h.lazy` builds a message again only when an argument is a new reference,
 * and the page builds its options anew each render. This hands back the last
 * options while the new ones are equal, so a key typed in the composer draws
 * no message again.
 */
const steady = <A>() => {
  let last: A | undefined;
  return (next: A): A => {
    if (last === undefined || !Equal.equals(last, next)) last = next;
    return last;
  };
};

const steadyDrawn = steady<Drawn>();

const MessageRow = (
  h: H,
  key: string,
  message: Message,
  index: number,
  streaming: boolean,
  stored: boolean,
  depth: number | undefined,
  editing: Controls["editing"],
  drawn: Drawn,
) =>
  MessageView(
    h,
    { key, index, message, streaming, stored },
    { ...drawn, depth, controls: { ...drawn.controls, editing } },
  );

const sizeOf = (shown: ReadonlyArray<Shown>) =>
  shown.reduce(
    (size, { message }) => size + message.mes.length + (message.extra?.reasoning?.length ?? 0),
    shown.length,
  );

/** The scroller the list opens with: to the message a search hit names, else to the end. */
const scrollerFor = (
  at: number | undefined,
  size: number,
  first: number,
  streaming: boolean,
  replyKey: string | null,
) =>
  at === undefined
    ? ScrollToEnd({ size, first, streaming, replyKey })
    : ScrollToMessage({ at, size });

const Rows = (h: H, shown: ReadonlyArray<Shown>, options: Drawn) => {
  const { editing } = options.controls;
  const drawn = steadyDrawn({
    portrait: options.portrait,
    controls: { ...options.controls, editing: null },
    persona: options.persona,
    media: options.media,
    display: options.display,
    showThinking: options.showThinking,
    showInternalStates: options.showInternalStates,
  });
  const depths = depthsOf(
    shown.map((row) => row.message.is_system === true),
    Math.max(0, options.controls.last - (shown.at(-1)?.index ?? 0)),
  );
  return shown.map((row, at) =>
    h.lazy(
      MessageRow,
      row.key,
      row.message,
      row.index,
      row.streaming,
      row.stored,
      depths[at],
      editingOf(editing, row.index),
      drawn,
    ),
  );
};

/** The chat's messages in a column that follows the newest while the reader is near the end. */
export const MessageList = (
  h: H,
  shown: ReadonlyArray<Shown>,
  options: Drawn & {
    /** The message a search hit opened the chat on, which the column jumps to. */
    readonly at: number | undefined;
    /** How many older messages sit before the first shown message. */
    readonly older: number;
    readonly loadingEarlier: boolean;
    /** Stable identity of an active reply started on this page, or null when none is streaming locally. */
    readonly replyKey: string | null;
  },
) =>
  h.div
    .class(cn("flex-1 overflow-x-hidden overflow-y-auto"))
    .onMount(
      scrollerFor(
        options.at,
        sizeOf(shown),
        shown[0]?.index ?? 0,
        shown.some((row) => row.streaming),
        options.replyKey,
      ),
    )
    .children(
      h.div
        .class(cn("mx-auto flex max-w-[56rem] flex-col gap-6 px-3 py-4 sm:px-7 sm:py-6"))
        .children(EarlierBar(h, options.older, options.loadingEarlier), ...Rows(h, shown, options)),
      AutoTranslate(h, shown, options.controls),
    );
