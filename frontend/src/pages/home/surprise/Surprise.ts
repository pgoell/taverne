import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Duration, Effect, Layer, Schema } from "effect";
import { Dices, Star, X } from "lucide";
import { portraitUrl, thumbnailUrl } from "../../../api/Taverne.ts";
import { ago } from "../../../components/ago/ago.ts";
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
  CompletedPreload: { round: Schema.Number, ready: Schema.Array(Schema.String) },
  FailedPortrait: { stem: Schema.String },
});
type SurpriseMessage = typeof SurpriseMessage.Type;

const SurpriseModel = Schema.Struct({
  round: Schema.Number,
  open: Schema.Boolean,
  drawn: Schema.Array(Schema.String),
  frames: Schema.Array(Schema.String),
  /** Every stem kept mounted in the portrait stage for this round so bitmaps stay decoded. */
  stage: Schema.Array(Schema.String),
  /** Stems whose 512x768 portrait failed to load and should fall back to their thumbnail. */
  fallback: Schema.Array(Schema.String),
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

/** How long shuffle frames wait before starting, and how long the landed pick waits. */
const SHUFFLE_PATIENCE = 1200;
const PICK_PATIENCE = 4000;

const preloadOne = (stem: string, url: string): Promise<string | null> =>
  new Promise<string | null>((done) => {
    const picture = new Image();
    picture.onload = () => {
      picture.decode().then(
        () => done(stem),
        () => done(stem),
      );
    };
    picture.onerror = () => done(null);
    picture.src = url;
  });

const raceTimeout = <A>(promise: Promise<A>, ms: number, fallback: A): Promise<A> =>
  Promise.race([promise, new Promise<A>((done) => setTimeout(() => done(fallback), ms))]);

const PreloadItem = Schema.Struct({ stem: Schema.String, url: Schema.String });

class Preload extends Command.Service<Preload>()("home/Preload", {
  args: {
    round: Schema.Number,
    pick: PreloadItem,
    frames: Schema.Array(PreloadItem),
  },
  success: SurpriseMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.succeed(
      ({
        round,
        pick,
        frames,
      }: {
        readonly round: number;
        readonly pick: typeof PreloadItem.Type;
        readonly frames: ReadonlyArray<typeof PreloadItem.Type>;
      }) =>
        Effect.promise(async () => {
          const ready = new Set<string>();
          const pickPromise = preloadOne(pick.stem, pick.url).then((ok) => {
            if (ok !== null) ready.add(ok);
          });
          const framePromises = frames.map((item) =>
            preloadOne(item.stem, item.url).then((ok) => {
              if (ok !== null) ready.add(ok);
            }),
          );
          await raceTimeout(Promise.all([pickPromise, ...framePromises]), SHUFFLE_PATIENCE, null);
          if (!ready.has(pick.stem)) {
            await raceTimeout(pickPromise, PICK_PATIENCE - SHUFFLE_PATIENCE, null);
          }
          return [...ready];
        }).pipe(Effect.map((ready) => SurpriseMessage.CompletedPreload({ round, ready }))),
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

/** The portrait URL the gallery shows for `stem`, so a shuffle reuses the pictures it already loaded. */
const urlOf = (candidates: ReadonlyMap<string, Candidate>, stem: string) =>
  portraitUrl(stem, candidates.get(stem)?.modified);

const srcOf = (
  candidates: ReadonlyMap<string, Candidate>,
  stem: string,
  fallback: ReadonlyArray<string>,
) =>
  fallback.includes(stem)
    ? thumbnailUrl(stem, candidates.get(stem)?.modified)
    : urlOf(candidates, stem);

const Portrait = (
  h: Html.H<SurpriseMessage>,
  options: {
    readonly face: string;
    readonly landed: Candidate | null;
    readonly loading: boolean;
    readonly stage: ReadonlyArray<string>;
    readonly fallback: ReadonlyArray<string>;
    readonly candidates: ReadonlyMap<string, Candidate>;
  },
) => {
  const { face, landed, loading, stage, fallback, candidates } = options;
  return h.div
    .class(
      cn(
        "relative mx-auto aspect-[2/3] w-full max-w-[min(15rem,30dvh)] overflow-hidden rounded-xl border border-border bg-muted shadow-xl shadow-black/50 sm:max-w-60",
        landed !== null && "surprise-landed",
      ),
    )
    .children(
      loading &&
        h.div
          .class(cn("absolute inset-0 flex items-center justify-center text-muted-foreground/60"))
          .attr("aria-hidden", "true")
          .children(Icon(h, Dices, "size-10 animate-pulse")),
      ...stage.map((stem) =>
        h.img
          .class(
            cn(
              "pointer-events-none absolute inset-0 size-full object-cover object-top",
              stem === face && !loading ? "opacity-100" : "opacity-0",
            ),
          )
          .attrs({
            loading: "eager",
            decoding: "sync",
            src: srcOf(candidates, stem, fallback),
            alt: stem === face ? (candidates.get(stem)?.name ?? stem) : "",
          })
          .on("error", SurpriseMessage.FailedPortrait({ stem }))
          .key(`${stem}:${fallback.includes(stem) ? "thumb" : "portrait"}`),
      ),
      landed?.fav === true &&
        h.span
          .class(
            cn(
              "absolute top-2.5 right-2.5 z-10 flex size-7 items-center justify-center rounded-full bg-black/45 text-dialogue",
            ),
          )
          .attr("aria-hidden", "true")
          .children(Icon(h, Star, "size-3.5 fill-current")),
    );
};

const Reveal = (
  h: Html.H<SurpriseMessage>,
  model: SurpriseModel,
  candidates: ReadonlyMap<string, Candidate>,
) => {
  const landed = !model.loading && model.frames.length === 0 ? model.pick : null;
  const face = model.loading ? "" : (model.frames[0] ?? model.pick?.stem ?? "");
  return h.dialog
    .class(
      cn(
        "m-auto max-h-[90dvh] w-[calc(100%-2rem)] max-w-sm overflow-y-auto rounded-2xl border border-border bg-glass-strong p-4 text-foreground shadow-2xl backdrop-blur-xl backdrop-saturate-150 backdrop:bg-black/55 backdrop:backdrop-blur-sm sm:p-5",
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
              "flex size-10 items-center justify-center rounded-full text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-8",
            ),
          )
          .attrs({ type: "button", "aria-label": "Close" })
          .on("click", SurpriseMessage.DismissedReveal())
          .children(Icon(h, X, "size-4")),
      ),
      Portrait(h, {
        face,
        landed,
        loading: model.loading,
        stage: model.stage,
        fallback: model.fallback,
        candidates,
      }),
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

const SurpriseDef = Html.component({
  name: "Surprise",
  props: SurpriseProps,
  model: SurpriseModel,
  message: SurpriseMessage,
  restore: (model) => ({ ...model, open: false, frames: [], stage: [], loading: false }),
});

const rolled = (model: SurpriseModel) => ({
  round: model.round + 1,
  open: true,
  frames: [],
  stage: [],
  fallback: [],
  loading: true,
  pick: null,
});

/**
 * The gallery's "Surprise me": a soft random pick among the characters the
 * gallery shows, which favours those not chatted with lately and never hands
 * back a recent pick, revealed after a short shuffle of faces.
 */
export const Surprise = SurpriseDef.make({
  init: () => ({
    round: 0,
    open: false,
    drawn: [],
    frames: [],
    stage: [],
    fallback: [],
    loading: false,
    pick: null,
  }),
  update: {
    ClickedSurprise: ($) => $.evolve(rolled($.model)).run(Roll.make({ round: $.model.round + 1 })),
    ClickedAnother: ($) => $.evolve(rolled($.model)).run(Roll.make({ round: $.model.round + 1 })),
    DismissedReveal: ($) => $.evolve({ open: false, frames: [], stage: [], loading: false }),
    CompletedRoll: ($, { round, rolls, still, now }) => {
      const candidates = $.props.candidates;
      if (round !== $.model.round || !$.model.open) return $.model;
      const pick = draw(candidates, $.model.drawn, rolls.at(-1) ?? 0, now);
      if (pick === undefined) return $.evolve({ open: false, loading: false });
      const frames = still ? [] : shuffleOf(candidates, rolls.slice(0, -1), pick.stem);
      const byStem = new Map(candidates.map((candidate) => [candidate.stem, candidate]));
      const uniqueFrames = [...new Set(frames)].filter((stem) => stem !== pick.stem);
      const stage = [pick.stem, ...uniqueFrames];
      return $.evolve({
        pick,
        frames,
        stage,
        loading: true,
        drawn: remember($.model.drawn, pick.stem, candidates.length),
      }).run(
        Preload.make({
          round,
          pick: { stem: pick.stem, url: urlOf(byStem, pick.stem) },
          frames: uniqueFrames.map((stem) => ({ stem, url: urlOf(byStem, stem) })),
        }),
      );
    },
    CompletedPreload: ($, { round, ready }) => {
      if (round !== $.model.round || !$.model.open) return $.model;
      const readySet = new Set(ready);
      const pickStem = $.model.pick?.stem;
      const frames: Array<string> = [];
      for (const stem of $.model.frames) {
        if (!readySet.has(stem) || frames.at(-1) === stem) continue;
        frames.push(stem);
      }
      if (frames.at(-1) === pickStem) frames.pop();
      const stage =
        pickStem === undefined
          ? []
          : [pickStem, ...new Set(frames)].filter(
              (stem, index, all) => all.indexOf(stem) === index,
            );
      const step = $.evolve({ loading: false, frames, stage });
      return frames.length === 0
        ? step
        : step.run(WaitForFrame.make({ round, pause: pauseBefore(frames.length) }));
    },
    CompletedWaitForFrame: ($, { round }) => {
      if (round !== $.model.round || !$.model.open) return $.model;
      const frames = $.model.frames.slice(1);
      const step = $.evolve({ frames });
      return frames.length === 0
        ? step
        : step.run(WaitForFrame.make({ round, pause: pauseBefore(frames.length) }));
    },
    FailedPortrait: ($, { stem }) =>
      $.model.fallback.includes(stem) ? $.model : $.evolve({ fallback: (held) => [...held, stem] }),
  },
  view: SurpriseDef.fragment((h, model: SurpriseModel) =>
    h.span.class(cn("contents")).children(
      h.button
        .class(
          cn(
            "inline-flex h-9 items-center gap-1.5 rounded-md px-2.5 text-xs font-medium text-primary transition-colors hover:bg-primary/15 disabled:opacity-40 sm:h-7",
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
