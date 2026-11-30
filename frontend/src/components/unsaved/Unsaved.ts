import { Command, Mount, Router, UiSchema } from "@effect/ui";
import { Html, HtmlSubscription } from "@effect/ui/html";
import { Effect, Option, Queue, Schema, Stream } from "effect";
import { AppRoute } from "../../routes.ts";
import { cn } from "../ui/cn.ts";
import { glass } from "../ui/glass.ts";

/** What a press on an anchor says about where it would take the reader. */
export type Press = {
  readonly button: number;
  readonly modified: boolean;
  readonly href: string | null;
  readonly target: string | null;
  readonly download: boolean;
};

/**
 * The in-app URL a press opens, or none when the browser keeps the press.
 * These are the rules `BrowserRouter`'s own interception follows
 * (`node_modules/@effect/ui/src/html/BrowserRouter.ts`), so the guard asks
 * about exactly the navigations the Router would otherwise have made.
 */
export const leavingFor = (press: Press, base: string): string | undefined => {
  if (press.button !== 0 || press.modified || press.download || press.href === null)
    return undefined;
  if (press.target !== null && press.target !== "" && press.target !== "_self") return undefined;
  let url: URL;
  let here: URL;
  try {
    url = new URL(press.href, base);
    here = new URL(base);
  } catch {
    return undefined;
  }
  if (url.origin !== here.origin) return undefined;
  const href = url.pathname + url.search + url.hash;
  return Option.isNone(AppRoute.parse(href)) ? undefined : href;
};

const anchorOf = (event: MouseEvent): Element | undefined =>
  event
    .composedPath()
    .find(
      (node): node is Element =>
        typeof node === "object" &&
        node !== null &&
        "localName" in node &&
        (node as Element).localName === "a" &&
        (node as Element).hasAttribute("href"),
    );

/**
 * Holds back every press on an in-app link and reports where it was going.
 * A payload carries no element, so the href cannot be read from a
 * `HtmlSubscription.onDocument` handler; the capture phase also puts this
 * ahead of the Router's own listener, which is registered on the bubble.
 */
const WatchLeaving = Mount.makeStream("WatchLeaving", {}, (node: HTMLElement) =>
  Stream.callback<string>(
    Effect.fnUntraced(function* (queue) {
      const owner = node.ownerDocument;
      const listen = (event: MouseEvent) => {
        const anchor = anchorOf(event);
        if (anchor === undefined) return;
        const href = leavingFor(
          {
            button: event.button,
            modified: event.metaKey || event.ctrlKey || event.shiftKey || event.altKey,
            href: anchor.getAttribute("href"),
            target: anchor.getAttribute("target"),
            download: anchor.hasAttribute("download"),
          },
          owner.baseURI,
        );
        if (href === undefined) return;
        event.preventDefault();
        Queue.offerUnsafe(queue, href);
      };
      yield* Effect.acquireRelease(
        Effect.sync(() => owner.addEventListener("click", listen, { capture: true })),
        () => Effect.sync(() => owner.removeEventListener("click", listen, { capture: true })),
      );
    }),
  ),
);

const UnsavedMessage = UiSchema.TaggedEnum({
  AskedLeaving: { href: Schema.String },
  RefusedLeaving: {},
  ClickedDiscard: {},
});
type UnsavedMessage = typeof UnsavedMessage.Type;

const UnsavedModel = Schema.Struct({
  asked: Schema.NullOr(Schema.String),
  leaving: Schema.Boolean,
});
type UnsavedModel = typeof UnsavedModel.Type;

const UnsavedDef = Html.component({
  name: "Unsaved",
  props: Schema.Struct({ dirty: Schema.Boolean }),
  model: UnsavedModel,
  message: UnsavedMessage,
  restore: false,
});

const keepButton = cn(
  "inline-flex h-9 shrink-0 items-center justify-center rounded-md bg-primary px-4 text-sm font-semibold whitespace-nowrap text-primary-foreground transition-colors hover:bg-primary/90",
);

const discardButton = cn(
  "inline-flex h-9 shrink-0 items-center justify-center rounded-md bg-destructive/15 px-4 text-sm font-semibold whitespace-nowrap text-destructive transition-colors hover:bg-destructive/25",
);

const Bar = (h: Html.H<UnsavedMessage>) =>
  h.div
    .class(
      cn(
        glass,
        "fixed inset-x-3 bottom-[5.5rem] z-50 flex flex-col gap-3 bg-popover p-4 shadow-2xl md:inset-x-auto md:right-4 md:bottom-4 md:flex-row md:items-center md:gap-4",
      ),
    )
    .attrs({ role: "alertdialog", "aria-label": "Unsaved changes" })
    .children(
      h.p.class(cn("text-sm")).children("Discard changes?"),
      h.div
        .class(cn("flex items-center gap-2"))
        .children(
          h.button
            .class(keepButton)
            .attr("type", "button")
            .on("click", UnsavedMessage.RefusedLeaving())
            .children("Keep editing"),
          h.button
            .class(discardButton)
            .attr("type", "button")
            .on("click", UnsavedMessage.ClickedDiscard())
            .children("Discard"),
        ),
    );

const view = UnsavedDef.fragment((h, model: UnsavedModel) =>
  h.div
    .class(cn("contents"))
    .children(
      h.props.dirty &&
        h.div
          .class(cn("hidden"))
          .onMount(WatchLeaving().pipe(Mount.map((href) => UnsavedMessage.AskedLeaving({ href })))),
      model.asked !== null && Bar(h),
    ),
);

/**
 * The guard an editor with unsaved edits renders: it warns before the tab
 * goes, holds back a press on any in-app link, and asks whether to discard.
 *
 * While a block is held `BrowserRouter` warns on unload for free, so the
 * editor needs nothing else. The block is dropped while the bar asks, and
 * stays dropped once the reader discards: a Command runs before the round's
 * Subscriptions are reconciled (`node_modules/@effect/ui/src/internal/kernel.ts`),
 * so a block still held here would refuse the navigation the reader asked for.
 */
export const Unsaved = UnsavedDef.make({
  init: () => ({ asked: null, leaving: false }),
  update: {
    AskedLeaving: ($, { href }) => ($.props.dirty ? $.evolve({ asked: href }) : $.model),
    RefusedLeaving: ($) => $.evolve({ asked: null }),
    ClickedDiscard: ($) => {
      const asked = $.model.asked;
      if (asked === null) return $.model;
      const route = AppRoute.parse(asked);
      return Option.isNone(route)
        ? $.evolve({ asked: null })
        : $.evolve({ asked: null, leaving: true }).run(
            Router.push(AppRoute, route.value).pipe(Command.asNoop),
          );
    },
  },
  subscriptions: ($) => [
    $.props.dirty && $.model.asked === null && !$.model.leaving && Router.blocked("unsaved"),
    $.model.asked !== null &&
      HtmlSubscription.onDocument("keydown", ({ key }) =>
        key === "Escape" ? UnsavedMessage.RefusedLeaving() : undefined,
      ),
  ],
  view,
});
