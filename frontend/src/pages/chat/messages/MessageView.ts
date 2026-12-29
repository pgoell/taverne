import { Component, Mount } from "@effect/ui";
import type { Html } from "@effect/ui/html";
import { Effect, Equal, Schema, Stream } from "effect";
import { Code2, EyeOff, ImageOff, X } from "lucide";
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
import { actionable, type Controls, Editor, type Shown, Swipes, Toolbar } from "./Controls.ts";
import { messageAttribute, ScrollToMessage } from "./jump.ts";
import { authorOf, type Message, sentAt, shownReasoning, shownText } from "./Message.ts";
import { Prose, render } from "./prose/Prose.ts";
import { type Display, depthsOf, display, type Placement } from "./prose/scripts/display.ts";
import { foldTrackers } from "./prose/scripts/trackers.ts";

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
 * style them too.
 */
const formattedCharacter = (
  text: string,
  options: Drawn,
  char: string,
  streaming: boolean,
): string => {
  const afterDisplay = shownAs(text, options, 2, char);
  if (afterDisplay !== text) return foldTrackers(afterDisplay, streaming);
  return shownAs(foldTrackers(text, streaming), options, 2, char);
};

const SourceView = (h: H, index: number, raw: string, formatted: string) =>
  h.div
    .class(
      cn(
        "mt-3 flex flex-col gap-2 rounded-lg border border-border bg-black/30 p-3 text-xs text-muted-foreground",
      ),
    )
    .children(
      h.div.class(cn("flex items-center gap-2 text-foreground")).children(
        Icon(h, Code2, "size-3.5 text-primary"),
        h.span.class(cn("font-medium")).children("Message source"),
        h.button
          .class(
            cn(
              "ml-auto inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
            ),
          )
          .attr("type", "button")
          .on("click", ChatPageMessage.ClickedToggleSource({ index }))
          .children(Icon(h, X, "size-3"), "Close"),
      ),
      h.div
        .class(cn("flex flex-col gap-1"))
        .children(
          h.span.class(cn("text-[11px] uppercase tracking-wide")).children("Raw"),
          h.pre
            .class(
              cn(
                "max-h-56 overflow-y-auto rounded border border-border bg-black/30 p-2 font-mono text-[11px] leading-5 whitespace-pre-wrap",
              ),
            )
            .children(raw === "" ? "(empty)" : raw),
        ),
      formatted !== raw &&
        h.div
          .class(cn("flex flex-col gap-1"))
          .children(
            h.span
              .class(cn("text-[11px] uppercase tracking-wide"))
              .children("After display scripts & folding"),
            h.pre
              .class(
                cn(
                  "max-h-56 overflow-y-auto rounded border border-border bg-black/30 p-2 font-mono text-[11px] leading-5 whitespace-pre-wrap",
                ),
              )
              .children(formatted),
          ),
    );

/**
 * What stands under text whose media was held back: what happened, and the
 * one button that settles it for this character. A group settles nothing of
 * its own, so there it only says what happened.
 */
export const BlockedMedia = (
  h: H,
  card: string | undefined,
  what = "External media in this message was blocked.",
) =>
  h.div
    .class(
      cn(
        "mt-3 flex flex-wrap items-center gap-x-3 gap-y-2 rounded-lg border border-dashed border-border bg-glass px-3 py-2 text-xs text-muted-foreground backdrop-blur-sm",
      ),
    )
    .attr("role", "status")
    .children(
      Icon(h, ImageOff, "size-4 shrink-0"),
      h.span.class(cn("min-w-0 flex-1")).children(what),
      card !== undefined &&
        h.button
          .class(
            cn(
              "inline-flex h-7 shrink-0 items-center rounded-md bg-primary px-2.5 text-xs font-semibold text-primary-foreground transition-colors hover:bg-primary/90",
            ),
          )
          .attr("type", "button")
          .on("click", ChatPageMessage.ClickedAllowMedia())
          .children("Allow for this character"),
    );

const pill = cn("rounded-full bg-muted px-2 py-0.5 text-[11px] text-muted-foreground");

const Avatar = (h: H, card: string, name: string) =>
  h.button
    .class(
      cn(
        "size-[38px] shrink-0 cursor-zoom-in overflow-hidden rounded-full ring-2 ring-border transition hover:ring-primary/60",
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
  const seconds = Math.round((message.extra?.reasoning_duration ?? 0) / 1000);
  return h.details
    .class(cn("group mb-3 rounded-md border border-border bg-black/25 text-sm"))
    .children(
      h.summary
        .class(cn("cursor-pointer list-none px-3 py-2 text-muted-foreground select-none"))
        .children(
          streaming && shownText(message) === ""
            ? "Thinking…"
            : seconds > 0
              ? `Thought for ${seconds} seconds`
              : "Thoughts",
        ),
      Prose(
        h,
        render(reasoning, options.media.policy, `m-${shown.index}-r`),
        "px-3 pb-3 text-muted-foreground",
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
        "flex size-[38px] shrink-0 items-center justify-center rounded-full text-sm font-semibold ring-2 ring-border",
        className,
      ),
    )
    .attr("aria-hidden", "true")
    .children(initialsOf(name));

/** Under a character's card: its actions from the left, its swipes on the right. */
const Footer = (h: H, shown: Shown, controls: Controls) => {
  const actions = actionable(shown, controls);
  const swipes = Swipes(h, shown, controls);
  if (!actions && swipes === undefined) return undefined;
  return h.footer
    .class(cn("mt-1.5 flex items-start gap-2"))
    .children(
      h.div
        .class(cn("min-w-0 flex-1"))
        .children(actions && Toolbar(h, shown, controls, "justify-start")),
      swipes,
    );
};

const CharacterMessage = (h: H, shown: Shown, options: Drawn) => {
  const { controls, media } = options;
  const { message, streaming } = shown;
  const card = authorOf(message) ?? options.portrait;
  const text = shownText(message);
  const formatted = formattedCharacter(text, options, message.name, streaming);
  const prose = render(formatted, media.policy, `m-${shown.index}`);
  const edited = editingText(shown, controls);
  const hidden = message.is_system === true;
  const rich = prose.rich;
  return h.article
    .class(cn("message-cv group flex flex-col"))
    .attr(messageAttribute, String(shown.index))
    .children(
      h.header
        .class(cn("mb-2 flex flex-wrap items-center gap-2.5"))
        .children(
          card === undefined
            ? Initials(h, message.name, "bg-muted")
            : Avatar(h, card, message.name),
          h.div
            .class(cn("min-w-0 max-w-full"))
            .children(
              h.div
                .class(cn("flex items-center gap-2 font-semibold"))
                .children(
                  h.span.class(cn("min-w-0 wrap-anywhere")).children(message.name),
                  message.extra?.token_count !== undefined &&
                    h.span.class(pill).children(`${message.extra.token_count}t`),
                  hidden && HiddenPill(h),
                ),
              h.div
                .class(cn("text-xs text-muted-foreground"))
                .children(`#${shown.index} · ${sentAt(message)}`),
            ),
        ),
      h.div
        .class(
          cn(
            "relative min-h-32 overflow-hidden rounded-xl border border-border bg-glass-strong p-4 transition-opacity sm:py-5 sm:pl-5",
            rich ? "sm:pr-5" : "sm:pr-52",
            hidden && "opacity-55",
          ),
        )
        .children(
          card !== undefined &&
            h.div
              .class(
                cn(
                  "pointer-events-none absolute right-0 bg-cover bg-[center_20%] bg-(image:--picture)",
                  rich
                    ? "mask-fade-corner top-0 h-44 w-48 opacity-15 sm:h-52 sm:w-64 sm:opacity-20"
                    : "mask-fade-left inset-y-0 w-44 opacity-25 sm:w-64 sm:opacity-85",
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
                cn("text-[15.5px]", (text === "" || edited !== undefined) && "hidden"),
              ),
              prose.blocked && edited === undefined && BlockedMedia(h, media.card),
              streaming && text === "" && Caret(h),
              edited !== undefined && Editor(h, edited),
              controls.source === shown.index &&
                edited === undefined &&
                SourceView(h, shown.index, message.mes, formatted),
              Pictures(h, message),
            ),
        ),
      Footer(h, shown, controls),
    );
};

const UserMessage = (h: H, shown: Shown, options: Drawn) => {
  const { controls, persona, media } = options;
  const edited = editingText(shown, controls);
  const formatted = shownAs(shownText(shown.message), options, 1);
  const prose = render(formatted, media.policy, `m-${shown.index}`);
  const hidden = shown.message.is_system === true;
  return h.article
    .class(
      cn(
        "message-cv group flex flex-row-reverse flex-wrap items-start gap-x-3 gap-y-1 self-end",
        edited === undefined ? "max-w-[92%] sm:max-w-[75%]" : "w-[92%] sm:w-[75%]",
      ),
    )
    .attr(messageAttribute, String(shown.index))
    .children(
      PersonaFace(h, {
        picture: userPicture(shown.message, persona),
        name: shown.message.name,
        className: "size-[38px] text-sm",
      }),
      h.div
        .class(
          cn(
            "min-w-0 flex-1 basis-48 rounded-xl border border-primary/20 bg-primary/10 px-4 py-3 transition-opacity",
            hidden && "opacity-55",
          ),
        )
        .children(
          h.div
            .class(cn("mb-1 flex items-center gap-2 text-xs text-muted-foreground"))
            .children(`${shown.message.name} · ${sentAt(shown.message)}`, hidden && HiddenPill(h)),
          Prose(h, prose, cn("text-[15.5px]", edited !== undefined && "hidden")),
          prose.blocked && edited === undefined && BlockedMedia(h, media.card),
          edited !== undefined && Editor(h, edited),
          controls.source === shown.index &&
            edited === undefined &&
            SourceView(h, shown.index, shown.message.mes, formatted),
          Pictures(h, shown.message),
        ),
      actionable(shown, controls) &&
        h.div
          .class(cn("flex w-full justify-end pr-12 sm:w-auto sm:self-center sm:pr-0"))
          .children(Toolbar(h, shown, controls)),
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

/**
 * Holds the list at its end: on mount, as messages grow, and as the box itself
 * shrinks under something that takes room below it, such as the quick reply
 * bar once its sets have been read. The messages' text is set by mounts that
 * run after this one, so the column grows after the first scroll; until the
 * reader scrolls up, away from the end, every growth is followed. A scroll
 * event can land after the column grew again, so only one that went up lets go.
 */
const ScrollToEnd = Mount.make(
  "ScrollToEnd",
  { args: { size: Schema.Number } },
  (node: HTMLElement, _args, changes) => {
    let pinned = true;
    let top = 0;
    const pin = () => {
      if (pinned) node.scrollTop = node.scrollHeight;
      top = node.scrollTop;
    };
    return Effect.sync(() => {
      pin();
      node.addEventListener(
        "scroll",
        () => {
          const near = node.scrollHeight - node.scrollTop - node.clientHeight < 240;
          pinned = near || (pinned && node.scrollTop >= top);
          top = node.scrollTop;
        },
        { passive: true },
      );
      const observer = new ResizeObserver(pin);
      observer.observe(node);
      for (const child of node.children) observer.observe(child);
    }).pipe(
      Effect.andThen(Stream.runForEach(changes, () => Effect.sync(pin))),
      Effect.andThen(Effect.never),
      Effect.as(Component.noop),
    );
  },
);

const sizeOf = (shown: ReadonlyArray<Shown>) =>
  shown.reduce(
    (size, { message }) => size + message.mes.length + (message.extra?.reasoning?.length ?? 0),
    shown.length,
  );

/** The scroller the list opens with: to the message a search hit names, else to the end. */
const scrollerFor = (at: number | undefined, size: number) =>
  at === undefined ? ScrollToEnd({ size }) : ScrollToMessage({ at, size });

const Rows = (h: H, shown: ReadonlyArray<Shown>, options: Drawn) => {
  const { editing } = options.controls;
  const drawn = steadyDrawn({
    portrait: options.portrait,
    controls: { ...options.controls, editing: null },
    persona: options.persona,
    media: options.media,
    display: options.display,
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
  },
) =>
  h.div
    .class(cn("flex-1 overflow-x-hidden overflow-y-auto"))
    .onMount(scrollerFor(options.at, sizeOf(shown)))
    .children(
      h.div
        .class(cn("mx-auto flex max-w-[56rem] flex-col gap-6 px-3 py-4 sm:px-7 sm:py-6"))
        .children(...Rows(h, shown, options)),
      AutoTranslate(h, shown, options.controls),
    );
