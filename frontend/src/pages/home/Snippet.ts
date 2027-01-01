import { Component, Mount } from "@effect/ui";
import type { Html } from "@effect/ui/html";
import { Effect, Schema, Stream } from "effect";
import { cn } from "../../components/ui/cn.ts";
import type { MediaPolicy } from "../../queries/settings/media/ReadExternalMedia.ts";
import { Prose, render } from "../chat/messages/prose/Prose.ts";
import { closeInternalStates } from "../chat/messages/prose/repair/repair.ts";
import { type Display, display } from "../chat/messages/prose/scripts/display.ts";
import { foldTrackers, stripInternalStates } from "../chat/messages/prose/scripts/trackers.ts";

const pattern = /(\*[^*]+\*|"[^"]+")/g;
const emptyPlaceholders = new Set(["[The chat is empty]", "[The message is empty]"]);

/** Rendering context for a chat message preview on Home. */
export interface PreviewOptions {
  readonly media: MediaPolicy;
  readonly display: Display;
}

/**
 * Formats a chat's last message for a compact preview: drops SillyTavern's
 * empty placeholders and internal-state tracker blocks, then runs active
 * display scripts at depth 0.
 */
export const formatPreview = (text: string, through: Display): string => {
  const trimmed = text.trim();
  if (trimmed === "" || emptyPlaceholders.has(trimmed)) return "";
  const prepared = closeInternalStates(trimmed, false);
  const cleaned = stripInternalStates(foldTrackers(prepared, false));
  const shown = display(cleaned, through, { placement: 2, depth: 0 });
  return stripInternalStates(shown).trim();
};

const syncOverflow = (node: HTMLElement) => {
  if (node.scrollHeight > node.clientHeight + 1) node.dataset.overflow = "true";
  else delete node.dataset.overflow;
};

const MarkOverflow = Mount.make(
  "MarkOverflow",
  { args: { html: Schema.String } },
  (node: HTMLElement, _args, changes) =>
    Effect.acquireRelease(
      Effect.sync(() => {
        const measure = () => requestAnimationFrame(() => syncOverflow(node));
        const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
        observer?.observe(node);
        if (node.firstElementChild !== null) observer?.observe(node.firstElementChild);
        measure();
        return { observer, measure };
      }),
      ({ observer }) => Effect.sync(() => observer?.disconnect()),
    ).pipe(
      Effect.andThen(({ measure }) =>
        changes.pipe(
          Stream.runForEach(() => Effect.sync(measure)),
          Effect.andThen(Effect.never),
        ),
      ),
      Effect.as(Component.noop),
    ),
);

/**
 * Renders a clamped preview of a chat's last message through the same Prose
 * renderer, display scripts, and media policy as the chat view, fading out
 * smoothly at the bottom only when the rendered content overflows.
 */
export const MessagePreview = <M>(h: Html.H<M>, text: string, options: PreviewOptions) => {
  const formatted = formatPreview(text, options.display);
  if (formatted === "") return false;
  const rendered = render(formatted, options.media, "hero-preview");
  return h.div
    .class(
      cn(
        "prose-preview pointer-events-none mb-2.5 max-h-24 max-w-2xl overflow-hidden select-none sm:mb-3 sm:max-h-36",
      ),
    )
    .onMount(MarkOverflow({ html: rendered.html }))
    .children(
      Prose(
        h,
        rendered,
        cn(
          "text-sm leading-relaxed text-foreground/85 [&_.prose-scene-bar]:mb-2 [&_.prose-scene-bar]:gap-1 [&_.prose-scene-bar]:pb-1.5 [&_.prose-scene-bar]:text-[11px] [&>p]:mb-1.5",
        ),
      ),
    );
};

/**
 * A line of roleplay text as a preview: `*actions*` in muted italics and
 * `"speech"` in the dialogue colour, bold and underline marks dropped, everything
 * else as typed.
 */
export const Snippet = <M>(h: Html.H<M>, text: string) =>
  text
    .replace(/\*\*|__/g, "")
    .split(pattern)
    .map((part, index) =>
      index % 2 === 0
        ? part
        : part.startsWith("*")
          ? h.em.class(cn("text-emphasis")).children(part.slice(1, -1))
          : h.span.class(cn("text-dialogue")).children(part),
    )
    .filter((part) => part !== "");
