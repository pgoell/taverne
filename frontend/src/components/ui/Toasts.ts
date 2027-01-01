import { Command, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Duration, Effect, Schema } from "effect";
import { CircleCheck, CircleX, Info, TriangleAlert, X } from "lucide";
import { cn } from "./cn.ts";
import { Icon } from "./Icon.ts";

/** How loud a toast is, which is what `/echo severity=` picks. */
export const Tone = Schema.Literals(["info", "success", "warning", "error"]);
export type Tone = typeof Tone.Type;

/** One toast on screen. */
export const Toast = Schema.Struct({
  id: Schema.Number,
  title: Schema.String,
  text: Schema.String,
  tone: Tone,
});
export type Toast = typeof Toast.Type;

export const ToastProviderMessage = UiSchema.TaggedEnum({
  RequestedToast: { title: Schema.String, text: Schema.String, tone: Tone },
  DismissedToast: { id: Schema.Number },
  CompletedWaitBeforeDismissal: { id: Schema.Number },
});
export type ToastProviderMessage = typeof ToastProviderMessage.Type;

/** How long a toast stays, by tone: a failure is worth reading twice. */
const stay = (tone: Tone) => (tone === "error" ? Duration.seconds(8) : Duration.seconds(4));

/** At most this many at once, the oldest dropped, so a loop cannot bury the page. */
const AT_ONCE = 4;

class WaitBeforeDismissal extends Command.Service<WaitBeforeDismissal>()(
  "toasts/WaitBeforeDismissal",
  { args: { id: Schema.Number, tone: Tone }, success: ToastProviderMessage },
) {
  static readonly layer = this.toLayer(
    Effect.succeed(({ id, tone }: { readonly id: number; readonly tone: Tone }) =>
      Effect.sleep(stay(tone)).pipe(
        Effect.as(ToastProviderMessage.CompletedWaitBeforeDismissal({ id })),
      ),
    ),
  );
}

const ToastProviderModel = Schema.Struct({ shown: Schema.Array(Toast), next: Schema.Number });

const without = (shown: ReadonlyArray<Toast>, id: number) => shown.filter((one) => one.id !== id);

/**
 * The owner of the toasts: anything under it asks for one with
 * `$.send(ToastProvider, ToastProviderMessage.RequestedToast(…))`, and
 * `ToastStack` draws them.
 *
 * The toasts outlive whatever asked for one, which is why an owner holds them
 * rather than the component that raised them: a script run that has ended
 * still leaves its `/echo` on screen.
 */
export const ToastProvider = Html.component({
  name: "ToastProvider",
  props: Schema.Struct({}),
  model: ToastProviderModel,
  message: ToastProviderMessage,
  shares: {
    value: ({ model }) => ({ shown: model.shown }),
    receives: ["RequestedToast", "DismissedToast"],
  },
  restore: false,
}).make({
  init: () => ({ shown: [], next: 1 }),
  update: {
    RequestedToast: ($, { title, text, tone }) =>
      $.evolve({
        shown: (shown) => [...shown, { id: $.model.next, title, text, tone }].slice(-AT_ONCE),
        next: (next) => next + 1,
      }).run(WaitBeforeDismissal.make({ id: $.model.next, tone })),
    DismissedToast: ($, { id }) => $.evolve({ shown: (shown) => without(shown, id) }),
    CompletedWaitBeforeDismissal: ($, { id }) => $.evolve({ shown: (shown) => without(shown, id) }),
  },
});

/**
 * What the `ToastProvider` needs, which the component that places it provides:
 * a headless owner cannot provide its own Layers.
 */
export const toastLayer = WaitBeforeDismissal.layer;

const marks = {
  info: { icon: Info, colour: "text-primary" },
  success: { icon: CircleCheck, colour: "text-emerald-300" },
  warning: { icon: TriangleAlert, colour: "text-amber-300" },
  error: { icon: CircleX, colour: "text-destructive" },
} as const;

const ToastStackMessage = UiSchema.TaggedEnum({ DismissedToast: { id: Schema.Number } });

const Card = (h: Html.H<typeof ToastStackMessage.Type>, toast: Toast) =>
  h.li
    .class(
      cn(
        "pointer-events-auto flex items-start gap-3 rounded-xl border border-border bg-glass-strong px-3 py-2.5 shadow-lg backdrop-blur-xl backdrop-saturate-150",
      ),
    )
    .attr("role", toast.tone === "error" ? "alert" : "status")
    .children(
      Icon(h, marks[toast.tone].icon, cn("mt-0.5", marks[toast.tone].colour)),
      h.div
        .class(cn("min-w-0 flex-1"))
        .children(
          toast.title !== "" &&
            h.p
              .class(cn("text-sm font-semibold break-words text-foreground"))
              .children(toast.title),
          h.p
            .class(cn("text-sm break-words whitespace-pre-wrap text-muted-foreground"))
            .children(toast.text),
        ),
      h.button
        .class(
          cn(
            "-my-1.5 -mr-1 flex size-10 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
          ),
        )
        .attrs({ type: "button", "aria-label": "Dismiss" })
        .on("click", ToastStackMessage.DismissedToast({ id: toast.id }))
        .children(Icon(h, X, "size-4")),
    );

/**
 * The toasts of the `ToastProvider` above it, newest last, over everything
 * else and clear of the thumb at the bottom of a phone.
 */
export const ToastStack = Html.component({
  name: "ToastStack",
  model: Schema.Null,
  message: ToastStackMessage,
  reads: { provider: ToastProvider },
}).make({
  init: () => null,
  update: ($, message) => $.send(ToastProvider, message),
  view: (h) =>
    h.ul
      .class(
        cn(
          "pointer-events-none fixed inset-x-2 top-[calc(env(safe-area-inset-top)+0.5rem)] z-50 flex flex-col gap-2 sm:inset-x-auto sm:top-4 sm:right-4 sm:w-96",
        ),
      )
      .attr("aria-live", "polite")
      .children(...h.reads.provider.shown.map((toast) => Card(h, toast))),
});
