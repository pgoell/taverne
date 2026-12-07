import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Duration, Effect, Layer, Schema } from "effect";
import { Dices, Star, X } from "lucide";
import { portraitUrl } from "../../../api/Taverne.ts";
import { ago } from "../../../components/ago.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { chatUrl } from "../../../routes.ts";
import { draw, remember } from "./odds.ts";

const Candidate = Schema.Struct({
  stem: Schema.String,
  name: Schema.String,
  fav: Schema.Boolean,
  modified: Schema.Number,
  last: Schema.NullOr(Schema.Number),
});
type Candidate = typeof Candidate.Type;

const SurpriseProps = Schema.Struct({ candidates: Schema.Array(Candidate) });

export const SurpriseMessage = UiSchema.TaggedEnum({
  ClickedSurprise: {},
  ClickedAnother: {},
  DismissedReveal: {},
  CompletedRoll: {
    round: Schema.Number,
    rolls: Schema.Array(Schema.Number),
    still: Schema.Boolean,
    now: Schema.Number,
  },
  CompletedWaitForFrame: { round: Schema.Number },
  CompletedPreload: { round: Schema.Number },
});
type SurpriseMessage = typeof SurpriseMessage.Type;

const SurpriseModel = Schema.Struct({
  round: Schema.Number,
  open: Schema.Boolean,
  drawn: Schema.Array(Schema.String),
  frames: Schema.Array(Schema.String),
  loading: Schema.Boolean,
  pick: Schema.NullOr(Candidate),
});
type SurpriseModel = typeof SurpriseModel.Type;

/** The pauses between the faces the shuffle flashes, slowing down as it settles. */
const PAUSES = [55, 60, 70, 80, 95, 115, 140, 175, 220];

/** The pause while `left` faces are still to come, so a shorter shuffle keeps the slow end. */
const pauseBefore = (left: number) => PAUSES[Math.max(0, PAUSES.length - left)] ?? 0;

class Roll extends Command.Service<Roll>()("home/Roll", {
  args: { round: Schema.Number },
  success: SurpriseMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.succeed(({ round }: { readonly round: number }) =>
      Effect.sync(() =>
        SurpriseMessage.CompletedRoll({
          round,
          rolls: Array.from({ length: PAUSES.length + 1 }, () => Math.random()),
          still: window.matchMedia("(prefers-reduced-motion: reduce)").matches,
          now: Date.now(),
        }),
      ),
    ),
  );
}

class WaitForFrame extends Command.Service<WaitForFrame>()("home/WaitForFrame", {
  args: { round: Schema.Number, pause: Schema.Number },
  success: SurpriseMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.succeed(({ round, pause }: { readonly round: number; readonly pause: number }) =>
      Effect.sleep(Duration.millis(pause)).pipe(
        Effect.as(SurpriseMessage.CompletedWaitForFrame({ round })),
      ),
    ),
  );
}

/** How long a shuffle waits for its faces to load before it starts anyway. */
const PATIENCE = 1500;

const loaded = (url: string) =>
  new Promise<void>((done) => {
    const picture = new Image();
    picture.onload = () => {
      picture.decode().then(done, done);
    };
    picture.onerror = () => done();
    picture.src = url;
  });

class Preload extends Command.Service<Preload>()("home/Preload", {
  args: { round: Schema.Number, urls: Schema.Array(Schema.String) },
  success: SurpriseMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.succeed(
      ({ round, urls }: { readonly round: number; readonly urls: ReadonlyArray<string> }) =>
        Effect.promise(() =>
          Promise.race([
            Promise.all(urls.map(loaded)),
            new Promise((done) => setTimeout(done, PATIENCE)),
          ]),
        ).pipe(Effect.as(SurpriseMessage.CompletedPreload({ round }))),
    ),
  );
}

/** The faces a shuffle flashes before it lands on `pick`, never one twice in a row. */
const shuffleOf = (
  candidates: ReadonlyArray<Candidate>,
  rolls: ReadonlyArray<number>,
  pick: string,
): ReadonlyArray<string> => {
  if (candidates.length < 2) return [];
  const frames: Array<string> = [];
  for (const roll of rolls) {
    const at = Math.floor(roll * candidates.length);
    const before = frames.at(-1);
    const face = candidates[at]?.stem;
    frames.push(
      face === before ? (candidates[(at + 1) % candidates.length]?.stem ?? pick) : (face ?? pick),
    );
  }
  if (frames.at(-1) === pick) frames.pop();
  return frames;
};

const button = cn(
  "inline-flex h-10 items-center justify-center gap-2 rounded-lg px-4 text-sm font-semibold transition-colors",
);

const reasonOf = (pick: Candidate) =>
  [
    pick.fav ? "A favourite" : "",
    pick.last === null ? "No recent chats" : `Last chatted ${ago(pick.last)}`,
  ]
    .filter((part) => part !== "")
    .join(" · ");

const Actions = (h: Html.H<SurpriseMessage>, landed: Candidate | null) =>
  h.div.class(cn("mt-4 flex gap-2")).children(
    h.a
      .class(
        cn(
          button,
          "min-w-0 flex-1 bg-primary text-primary-foreground hover:bg-primary/90",
          landed === null && "pointer-events-none opacity-50",
        ),
      )
      .attrs({
        href: landed === null ? "#" : chatUrl(landed.stem),
        "aria-disabled": String(landed === null),
      })
      .children(
        h.span
          .class(cn("truncate"))
          .children(landed === null ? "Chat" : `Chat with ${landed.name}`),
      ),
    h.button
      .class(cn(button, "bg-muted text-foreground hover:bg-accent disabled:opacity-50"))
      .attr("type", "button")
      .disabled(landed === null)
      .on("click", SurpriseMessage.ClickedAnother())
      .children(Icon(h, Dices, "size-4"), "Another"),
  );

const Portrait = (
  h: Html.H<SurpriseMessage>,
  face: string,
  landed: Candidate | null,
  url: string,
) =>
  h.div
    .class(
      cn(
        "relative mx-auto aspect-[2/3] w-full max-w-60 overflow-hidden rounded-xl border border-border bg-muted bg-cover bg-center bg-(image:--picture) shadow-xl shadow-black/50",
        landed !== null && "surprise-landed",
      ),
    )
    .style(face === "" ? {} : { "--picture": `url("${url}")` })
    .children(
      landed?.fav === true &&
        h.span
          .class(
            cn(
              "absolute top-2.5 right-2.5 flex size-7 items-center justify-center rounded-full bg-black/45 text-dialogue",
            ),
          )
          .attr("aria-hidden", "true")
          .children(Icon(h, Star, "size-3.5 fill-current")),
    );

const Reveal = (
  h: Html.H<SurpriseMessage>,
  model: SurpriseModel,
  candidates: ReadonlyMap<string, Candidate>,
) => {
  const landed = model.frames.length === 0 ? model.pick : null;
  const face = model.loading ? "" : (model.frames[0] ?? model.pick?.stem ?? "");
  return h.dialog
    .class(
      cn(
        "m-auto w-[calc(100%-2rem)] max-w-sm rounded-2xl border border-border bg-glass-strong p-4 text-foreground shadow-2xl backdrop-blur-xl backdrop-saturate-150 backdrop:bg-black/55 backdrop:backdrop-blur-sm sm:p-5",
      ),
    )
    .attr("aria-label", "Surprise pick")
    .modal(true)
    .on("cancel", SurpriseMessage.DismissedReveal())
    .on("close", SurpriseMessage.DismissedReveal())
    .children(
      h.div.class(cn("mb-3 flex items-center justify-between")).children(
        h.p
          .class(cn("text-xs tracking-widest text-muted-foreground uppercase"))
          .children(landed === null ? "Shuffling…" : "Tonight's company"),
        h.button
          .class(
            cn(
              "flex size-8 items-center justify-center rounded-full text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
            ),
          )
          .attrs({ type: "button", "aria-label": "Close" })
          .on("click", SurpriseMessage.DismissedReveal())
          .children(Icon(h, X, "size-4")),
      ),
      Portrait(h, face, landed, urlOf(candidates, face)),
      h.div
        .class(cn("mt-4 min-h-14 text-center"))
        .attr("aria-live", "polite")
        .children(
          h.h2
            .class(
              cn(
                "truncate font-serif text-2xl transition-opacity",
                landed === null && "opacity-50",
              ),
            )
            .children(landed?.name ?? candidates.get(face)?.name ?? ""),
          landed !== null &&
            h.p.class(cn("mt-1 text-sm text-muted-foreground")).children(reasonOf(landed)),
        ),
      Actions(h, landed),
      h.p
        .class(cn("mt-3 text-center text-xs text-muted-foreground"))
        .children("Favours characters you haven't talked to in a while."),
    );
};

/** The portrait URL the gallery shows for `stem`, so a shuffle reuses the pictures it already loaded. */
const urlOf = (candidates: ReadonlyMap<string, Candidate>, stem: string) =>
  portraitUrl(stem, candidates.get(stem)?.modified);

const SurpriseDef = Html.component({
  name: "Surprise",
  props: SurpriseProps,
  model: SurpriseModel,
  message: SurpriseMessage,
  restore: (model) => ({ ...model, open: false, frames: [], loading: false }),
});

const rolled = (model: SurpriseModel) => ({
  round: model.round + 1,
  open: true,
  frames: [],
  loading: false,
  pick: null,
});

/**
 * The gallery's "Surprise me": a soft random pick among the characters the
 * gallery shows, which favours those not chatted with lately and never hands
 * back a recent pick, revealed after a short shuffle of faces.
 */
export const Surprise = SurpriseDef.make({
  init: () => ({ round: 0, open: false, drawn: [], frames: [], loading: false, pick: null }),
  update: {
    ClickedSurprise: ($) => $.evolve(rolled($.model)).run(Roll.make({ round: $.model.round + 1 })),
    ClickedAnother: ($) => $.evolve(rolled($.model)).run(Roll.make({ round: $.model.round + 1 })),
    DismissedReveal: ($) => $.evolve({ open: false, frames: [], loading: false }),
    CompletedRoll: ($, { round, rolls, still, now }) => {
      const candidates = $.props.candidates;
      if (round !== $.model.round || !$.model.open) return $.model;
      const pick = draw(candidates, $.model.drawn, rolls.at(-1) ?? 0, now);
      if (pick === undefined) return $.evolve({ open: false });
      const frames = still ? [] : shuffleOf(candidates, rolls.slice(0, -1), pick.stem);
      const step = $.evolve({
        pick,
        frames,
        drawn: remember($.model.drawn, pick.stem, candidates.length),
      });
      if (frames.length === 0) return step;
      const byStem = new Map(candidates.map((candidate) => [candidate.stem, candidate]));
      const urls = [...new Set([pick.stem, ...frames])].map((stem) => urlOf(byStem, stem));
      return step.evolve({ loading: true }).run(Preload.make({ round, urls }));
    },
    CompletedPreload: ($, { round }) => {
      if (round !== $.model.round || !$.model.open) return $.model;
      const step = $.evolve({ loading: false });
      return $.model.frames.length === 0
        ? step
        : step.run(WaitForFrame.make({ round, pause: pauseBefore($.model.frames.length) }));
    },
    CompletedWaitForFrame: ($, { round }) => {
      if (round !== $.model.round || !$.model.open) return $.model;
      const frames = $.model.frames.slice(1);
      const step = $.evolve({ frames });
      return frames.length === 0
        ? step
        : step.run(WaitForFrame.make({ round, pause: pauseBefore(frames.length) }));
    },
  },
  view: SurpriseDef.fragment((h, model: SurpriseModel) =>
    h.span.class(cn("contents")).children(
      h.button
        .class(
          cn(
            "inline-flex h-7 items-center gap-1.5 rounded-md px-2.5 text-xs font-medium text-primary transition-colors hover:bg-primary/15 disabled:opacity-40",
          ),
        )
        .attrs({ type: "button", title: "Pick a character for me" })
        .disabled(h.props.candidates.length === 0)
        .on("click", SurpriseMessage.ClickedSurprise())
        .children(Icon(h, Dices, "size-3.5"), "Surprise me"),
      model.open &&
        Reveal(
          h,
          model,
          new Map(h.props.candidates.map((candidate) => [candidate.stem, candidate])),
        ),
    ),
  ),
}).pipe(Component.provide(Layer.mergeAll(Roll.layer, WaitForFrame.layer, Preload.layer)));
