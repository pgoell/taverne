import { Query } from "@effect/ui";
import { Context, Effect, Layer, Queue, Schema, Stream } from "effect";
import { chunks } from "./narrate.ts";

/** One of the voices the browser offers, as the settings panel lists it. */
export const Voice = Schema.Struct({ name: Schema.String, lang: Schema.String });
export type Voice = typeof Voice.Type;

/**
 * What is to be read aloud: text already shaped, in the voice chosen for
 * whoever said it, or the browser's own voice where that is `undefined`.
 */
export interface Said {
  readonly text: string;
  readonly voice: string | undefined;
  readonly rate: number;
  readonly pitch: number;
}

/** A piece the microphone heard: the words so far, and whether it has settled on them. */
export interface Heard {
  readonly text: string;
  readonly settled: boolean;
}

/**
 * The part of the Web Speech API's `SpeechRecognition` taverne uses. The DOM
 * types ship its events but not the interface, and the browsers that have it
 * still reach it under `webkitSpeechRecognition`
 * (<https://developer.mozilla.org/en-US/docs/Web/API/SpeechRecognition>).
 */
interface Listening {
  continuous: boolean;
  interimResults: boolean;
  lang: string;
  onresult: ((event: SpeechRecognitionEvent) => void) | null;
  onerror: ((event: SpeechRecognitionErrorEvent) => void) | null;
  onend: (() => void) | null;
  start: () => void;
  stop: () => void;
}

type Ears = { new (): Listening };

const ears = (): Ears | undefined => {
  const api = globalThis as {
    SpeechRecognition?: Ears;
    webkitSpeechRecognition?: Ears;
  };
  return api.SpeechRecognition ?? api.webkitSpeechRecognition;
};

const mouth = (): SpeechSynthesis | undefined =>
  typeof globalThis.speechSynthesis === "undefined" ? undefined : globalThis.speechSynthesis;

/** How long the browser is given to fill its voice list, which it loads on its own. */
const SETTLE = "150 millis";

const byLanguage = (one: Voice, other: Voice) =>
  one.lang.localeCompare(other.lang) || one.name.localeCompare(other.name);

/** Reads one piece aloud, and ends when the browser has read it, failed over it, or was stopped. */
const piece = (synthesis: SpeechSynthesis, said: Said, text: string) =>
  Effect.callback<void>((resume) => {
    const utterance = new SpeechSynthesisUtterance(text);
    const voice =
      said.voice === undefined
        ? undefined
        : synthesis.getVoices().find((offered) => offered.name === said.voice);
    if (voice !== undefined) utterance.voice = voice;
    utterance.rate = said.rate;
    utterance.pitch = said.pitch;
    utterance.onend = () => resume(Effect.void);
    utterance.onerror = () => resume(Effect.void);
    synthesis.speak(utterance);
    return Effect.sync(() => {
      synthesis.cancel();
    });
  });

const heardIn = (event: SpeechRecognitionEvent): ReadonlyArray<Heard> =>
  Array.from({ length: event.results.length - event.resultIndex }, (_, offset) => {
    const result = event.results[event.resultIndex + offset];
    const text = result?.[0]?.transcript;
    return text === undefined ? [] : [{ text, settled: result?.isFinal === true }];
  }).flat();

const hearing = (Ears: Ears) =>
  Stream.callback<Heard>((queue) =>
    Effect.acquireRelease(
      Effect.sync(() => {
        const listening = new Ears();
        listening.continuous = true;
        listening.interimResults = true;
        listening.lang = navigator.language;
        listening.onresult = (event) => {
          for (const heard of heardIn(event)) Queue.offerUnsafe(queue, heard);
        };
        listening.onerror = () => {
          Queue.endUnsafe(queue);
        };
        listening.onend = () => {
          Queue.endUnsafe(queue);
        };
        listening.start();
        return listening;
      }),
      (listening) =>
        Effect.sync(() => {
          listening.onend = null;
          listening.stop();
        }),
    ),
  );

/**
 * The browser's own voice and ears. Every call into the Web Speech API goes
 * through here, so a test runs the chat against a stub, and a browser that has
 * neither API says so instead of failing.
 */
export class Speaker extends Context.Service<
  Speaker,
  {
    /** Whether this browser can read anything aloud. */
    readonly speaks: boolean;
    /** Whether this browser can hear anything. */
    readonly listens: boolean;
    /** The voices on offer, which is empty where the browser ships none. */
    readonly voices: Effect.Effect<ReadonlyArray<Voice>>;
    /** Reads `said` aloud in pieces, and ends once the last is read or it is interrupted. */
    readonly say: (said: Said) => Effect.Effect<void>;
    /** What the microphone hears, until the stream is interrupted or the browser stops. */
    readonly hear: Stream.Stream<Heard>;
  }
>()("taverne/speech/Speaker") {
  static readonly layer = Layer.sync(Speaker, () => {
    const synthesis = mouth();
    const Ears = ears();
    return {
      speaks: synthesis !== undefined,
      listens: Ears !== undefined,
      voices:
        synthesis === undefined
          ? Effect.succeed([])
          : Effect.sleep(SETTLE).pipe(
              Effect.map(() =>
                synthesis
                  .getVoices()
                  .map(({ name, lang }) => ({ name, lang }))
                  .sort(byLanguage),
              ),
            ),
      say: (said: Said) =>
        synthesis === undefined || said.text === ""
          ? Effect.void
          : Effect.forEach(chunks(said.text), (text) => piece(synthesis, said, text), {
              discard: true,
            }),
      hear: Ears === undefined ? Stream.empty : hearing(Ears),
    };
  });
}

/** What this browser can do with speech, and the voices it offers. */
export class ListVoices extends Query.Service<ListVoices>()("queries/ListVoices", {
  success: Schema.Struct({
    speaks: Schema.Boolean,
    listens: Schema.Boolean,
    voices: Schema.Array(Voice),
  }),
  error: Schema.String,
  staleTime: "5 minutes",
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const speaker = yield* Speaker;
      return () =>
        Effect.map(speaker.voices, (voices) => ({
          speaks: speaker.speaks,
          listens: speaker.listens,
          voices,
        }));
    }),
  );
}

/**
 * Reading `said` aloud as the Stream of a Subscription: it answers `done` when
 * the browser has finished, and stops the browser when its key leaves.
 */
export const reading = <M>(said: ReadonlyArray<Said>, done: M): Stream.Stream<M, never, Speaker> =>
  Stream.fromEffect(
    Effect.flatMap(Speaker, (speaker) =>
      Effect.as(Effect.forEach(said, speaker.say, { discard: true }), done),
    ),
  );

/** What the microphone hears, as the Stream of a Subscription. */
export const listening = <M>(
  heard: (piece: Heard) => M,
  ended: M,
): Stream.Stream<M, never, Speaker> =>
  Stream.unwrap(
    Effect.map(Speaker, (speaker) =>
      speaker.hear.pipe(Stream.map(heard), Stream.concat(Stream.make(ended))),
    ),
  );
