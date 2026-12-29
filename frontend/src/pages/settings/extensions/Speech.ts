import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import type { Speech_Settings } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { input, Note, Panel, quietButton, saveButton } from "../../../components/ui/Panel.ts";
import { ListCharacters } from "../../../queries/characters/ListCharacters.ts";
import { ReadSpeech } from "../../../queries/settings/ReadSpeech.ts";
import { SettingsTag } from "../../../queries/tags.ts";
import {
  DEFAULT_VOICE,
  DISABLED_VOICE,
  OPENAI,
  read,
  type Speech as Settings,
  SYSTEM,
} from "../../chat/extensions/speech/narrate.ts";
import { ListVoices, Speaker, type Voice } from "../../chat/extensions/speech/Speaker.ts";

const SpeechMessage = UiSchema.TaggedEnum({
  PickedProvider: { provider: Schema.String },
  UpdatedOpenAi: { key: Schema.Literals(["url", "model", "voice"]), value: Schema.String },
  ToggledSetting: { key: Schema.String, on: Schema.Boolean },
  UpdatedRate: { rate: Schema.Number },
  UpdatedPitch: { pitch: Schema.Number },
  PickedVoice: { name: Schema.String, voice: Schema.String },
  ClickedSave: {},
  ClickedDiscard: {},
  SucceededSave: {},
  FailedSave: { reason: Schema.String },
});
type SpeechMessage = typeof SpeechMessage.Type;

class SaveSpeech extends Command.Service<SaveSpeech>()("settings/SaveSpeech", {
  args: { settings: Schema.Record(Schema.String, Schema.Json) },
  success: SpeechMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ settings }) =>
        withReason(taverne.changeSpeechSettings({ payload: settings as Speech_Settings })).pipe(
          Effect.match({
            onSuccess: () => SpeechMessage.SucceededSave(),
            onFailure: (reason) => SpeechMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

/** One switch of the panel: its key in `extension_settings.tts` and what it reads as. */
interface Flag {
  readonly key: string;
  readonly of: (settings: Settings) => boolean;
  readonly label: string;
  readonly hint: string;
}

const speaking: ReadonlyArray<Flag> = [
  {
    key: "enabled",
    of: (speech) => speech.enabled,
    label: "Speech",
    hint: "Offers Speak on each message and lets replies be read aloud.",
  },
  {
    key: "auto_generation",
    of: (speech) => speech.autoGeneration,
    label: "Read each reply aloud",
    hint: "A reply is read as soon as it has arrived.",
  },
  {
    key: "narrate_user",
    of: (speech) => speech.narrateUser,
    label: "Read your own messages too",
    hint: "Offers Speak on what you wrote, not only on what was answered.",
  },
];

const shaping: ReadonlyArray<Flag> = [
  {
    key: "narrate_quoted_only",
    of: (speech) => speech.quotedOnly,
    label: "Only what is in quotes",
    hint: "Reads the quoted parts and joins them, and the whole message when it has none.",
  },
  {
    key: "narrate_dialogues_only",
    of: (speech) => speech.dialoguesOnly,
    label: "Drop what asterisks hold",
    hint: "Leaves out the actions between asterisks instead of reading them.",
  },
  {
    key: "pass_asterisks",
    of: (speech) => speech.passAsterisks,
    label: "Keep the asterisks",
    hint: "Reads the asterisks as they stand rather than taking them out.",
  },
  {
    key: "narrate_translated_only",
    of: (speech) => speech.translatedOnly,
    label: "Read the translation",
    hint: "Reads what a translation wrote over a message, where it has one.",
  },
  {
    key: "skip_codeblocks",
    of: (speech) => speech.skipCodeblocks,
    label: "Skip code blocks",
    hint: "Leaves out anything fenced in ``` or ~~~.",
  },
  {
    key: "skip_tags",
    of: (speech) => speech.skipTags,
    label: "Skip tags",
    hint: "Leaves out a tag and everything up to its close.",
  },
];

const SpeechModel = Schema.Struct({
  provider: Schema.NullOr(Schema.String),
  openai: Schema.Record(Schema.String, Schema.String),
  flags: Schema.Record(Schema.String, Schema.Boolean),
  rate: Schema.NullOr(Schema.Number),
  pitch: Schema.NullOr(Schema.Number),
  voices: Schema.Record(Schema.String, Schema.String),
  status: Schema.String,
  error: Schema.String,
});
type SpeechModel = typeof SpeechModel.Type;

const empty: SpeechModel = {
  provider: null,
  openai: {},
  flags: {},
  rate: null,
  pitch: null,
  voices: {},
  status: "",
  error: "",
};

const SpeechDef = Html.component({
  name: "SpeechSettings",
  model: SpeechModel,
  message: SpeechMessage,
  queries: {
    speech: { query: ReadSpeech, args: () => ({}) },
    browser: { query: ListVoices, args: () => ({}) },
    characters: { query: ListCharacters, args: () => ({}) },
  },
});

type H = Html.H<SpeechMessage>;

const orUndefined = <A, E>(result: AsyncResult.AsyncResult<A, E>): A | undefined =>
  AsyncResult.getOrElse(result, () => undefined);

const dirty = (model: SpeechModel) =>
  model.provider !== null ||
  Object.keys(model.openai).length > 0 ||
  Object.keys(model.flags).length > 0 ||
  Object.keys(model.voices).length > 0 ||
  model.rate !== null ||
  model.pitch !== null;

/** Every setting as it would stand once the draft is saved. */
const saved = (speech: Settings, model: SpeechModel): Record<string, Schema.Json> => {
  const voiceMap: Record<string, string> = { ...speech.voiceMap };
  for (const [name, voice] of Object.entries(model.voices)) {
    if (voice === "") delete voiceMap[name];
    else voiceMap[name] = voice;
  }
  const flag = (held: Flag) => model.flags[held.key] ?? held.of(speech);
  return {
    ...Object.fromEntries([...speaking, ...shaping].map((held) => [held.key, flag(held)])),
    currentProvider: model.provider ?? (speech.provider === OPENAI ? OPENAI : SYSTEM),
    System: {
      voiceMap,
      rate: model.rate ?? speech.rate,
      pitch: model.pitch ?? speech.pitch,
    },
    "OpenAI Compatible": {
      provider_endpoint: model.openai.url ?? speech.openai.url,
      model: model.openai.model ?? speech.openai.model,
      voiceMap: {
        ...speech.openai.voiceMap,
        [DEFAULT_VOICE]: model.openai.voice ?? speech.openai.voice,
      },
    },
  };
};

const Switch = (h: H, held: Flag, on: boolean, changed: boolean) =>
  h.label.class(cn("flex cursor-pointer items-start gap-3")).children(
    h.input
      .class(cn("mt-0.5 size-4 shrink-0 accent-(--primary)"))
      .attr("type", "checkbox")
      .checked(on)
      .on("change", ({ checked }) => SpeechMessage.ToggledSetting({ key: held.key, on: checked })),
    h.span
      .class(cn("flex flex-col"))
      .children(
        h.span
          .class(cn("text-sm font-medium"))
          .children(held.label, changed && h.span.class(cn("ml-1.5 text-primary")).children("•")),
        h.span.class(cn("text-xs text-muted-foreground")).children(held.hint),
      ),
  );

const Switches = (h: H, held: ReadonlyArray<Flag>, speech: Settings, model: SpeechModel) =>
  h.div
    .class(cn("grid gap-4 sm:grid-cols-2"))
    .children(
      ...held.map((flag) =>
        Switch(
          h,
          flag,
          model.flags[flag.key] ?? flag.of(speech),
          model.flags[flag.key] !== undefined,
        ),
      ),
    );

const Slider = (
  h: H,
  label: string,
  value: number,
  bounds: { readonly min: number; readonly max: number },
  changed: (value: number) => SpeechMessage,
) =>
  h.label.class(cn("grid grid-cols-[1fr_auto] items-center gap-x-4 gap-y-1.5")).children(
    h.span.class(cn("text-sm font-medium")).children(label),
    h.span.class(cn("text-sm tabular-nums text-muted-foreground")).children(value.toFixed(2)),
    h.input
      .class(cn("col-span-2 w-full accent-(--primary)"))
      .attrs({
        type: "range",
        min: String(bounds.min),
        max: String(bounds.max),
        step: "0.05",
      })
      .value(String(value))
      .on("input", ({ value }) => changed(Number(value))),
  );

/** The names the voice map is set for: every character, and anything already in the map. */
const named = (speech: Settings, characters: ReadonlyArray<string>): ReadonlyArray<string> => [
  ...new Set([...characters, ...Object.keys(speech.voiceMap)]),
];

const unlisted = (chosen: string, voices: ReadonlyArray<Voice>) =>
  !["", DISABLED_VOICE, DEFAULT_VOICE].includes(chosen) &&
  !voices.some((voice) => voice.name === chosen);

const VoiceRow = (
  h: H,
  name: string,
  chosen: string,
  voices: ReadonlyArray<Voice>,
  changed: boolean,
) =>
  h.label.class(cn("grid grid-cols-[1fr_auto] items-center gap-3")).children(
    h.span
      .class(cn("min-w-0 truncate text-sm"))
      .children(name, changed && h.span.class(cn("ml-1.5 text-primary")).children("•")),
    h.select
      .class(cn("h-9 max-w-52 rounded-md border border-border bg-input px-2 text-sm"))
      .attr("aria-label", `Voice for ${name}`)
      .value(chosen)
      .on("change", ({ value }) => SpeechMessage.PickedVoice({ name, voice: value }))
      .children(
        h.option.attr("value", "").children("Browser default"),
        h.option.attr("value", DISABLED_VOICE).children("Silent"),
        name !== DEFAULT_VOICE &&
          h.option.attr("value", DEFAULT_VOICE).children(`Same as ${DEFAULT_VOICE}`),
        unlisted(chosen, voices) &&
          h.option.attr("value", chosen).children(`${chosen} (not in this browser)`),
        ...voices.map((voice) =>
          h.option.attr("value", voice.name).children(`${voice.name} · ${voice.lang}`),
        ),
      ),
  );

const OpenAiPanel = (h: H, speech: Settings, model: SpeechModel) =>
  Panel(
    h,
    "OpenAI-compatible speech server",
    "Works with OpenAI (https://api.openai.com/v1/audio/speech) or local servers such as Kokoro-FastAPI and Speaches. Your OpenAI key is only sent to api.openai.com.",
  ).children(
    h.label.class(cn("flex flex-col gap-1.5")).children(
      h.span.class(cn("text-sm font-medium")).children("Endpoint URL"),
      h.input
        .class(input)
        .attrs({ type: "url", placeholder: "https://api.openai.com/v1/audio/speech" })
        .value(model.openai.url ?? speech.openai.url)
        .on("input", ({ value }) => SpeechMessage.UpdatedOpenAi({ key: "url", value })),
    ),
    h.div.class(cn("grid gap-4 sm:grid-cols-2")).children(
      h.label.class(cn("flex flex-col gap-1.5")).children(
        h.span.class(cn("text-sm font-medium")).children("Model"),
        h.input
          .class(input)
          .attrs({ placeholder: "tts-1" })
          .value(model.openai.model ?? speech.openai.model)
          .on("input", ({ value }) => SpeechMessage.UpdatedOpenAi({ key: "model", value })),
      ),
      h.label.class(cn("flex flex-col gap-1.5")).children(
        h.span.class(cn("text-sm font-medium")).children("Default voice"),
        h.input
          .class(input)
          .attrs({ placeholder: "alloy" })
          .value(model.openai.voice ?? speech.openai.voice)
          .on("input", ({ value }) => SpeechMessage.UpdatedOpenAi({ key: "voice", value })),
      ),
    ),
  );

const view = SpeechDef.view((h, model) => {
  const speech = read(orUndefined(h.queries.speech));
  const browser = orUndefined(h.queries.browser);
  const characters = orUndefined(h.queries.characters) ?? [];
  const voices = browser?.voices ?? [];
  const provider = model.provider ?? (speech.provider === OPENAI ? OPENAI : SYSTEM);
  const chosen = (name: string) => model.voices[name] ?? speech.voiceMap[name] ?? "";
  return h.div.class(cn("flex flex-col gap-4")).children(
    Panel(
      h,
      "Speech",
      "Read messages aloud via your browser or an OpenAI-compatible TTS server.",
    ).children(
      h.label.class(cn("flex flex-col gap-1.5 sm:max-w-xs")).children(
        h.span.class(cn("text-sm font-medium")).children("Provider"),
        h.select
          .class(input)
          .value(provider)
          .on("change", ({ value }) => SpeechMessage.PickedProvider({ provider: value }))
          .children(
            h.option.attr("value", SYSTEM).children("Browser voices (System)"),
            h.option.attr("value", OPENAI).children("OpenAI-compatible server (/audio/speech)"),
          ),
      ),
      Switches(h, speaking, speech, model),
      provider === SYSTEM &&
        browser !== undefined &&
        !browser.speaks &&
        Note(h, "This browser cannot speak; switch to an OpenAI-compatible server above."),
      browser !== undefined &&
        !browser.listens &&
        Note(h, "This browser cannot listen, so the composer shows no microphone."),
    ),
    provider === OPENAI && OpenAiPanel(h, speech, model),
    Panel(h, "What is read", "What a message loses before it is read aloud.").children(
      Switches(h, shaping, speech, model),
    ),
    provider === SYSTEM &&
      Panel(h, "Voices", "Which of the browser's voices reads for whom.").children(
        h.div.class(cn("grid gap-5 sm:grid-cols-2")).children(
          Slider(h, "Rate", model.rate ?? speech.rate, { min: 0.1, max: 2 }, (rate) =>
            SpeechMessage.UpdatedRate({ rate }),
          ),
          Slider(h, "Pitch", model.pitch ?? speech.pitch, { min: 0, max: 2 }, (pitch) =>
            SpeechMessage.UpdatedPitch({ pitch }),
          ),
        ),
        voices.length === 0 &&
          Note(h, "This browser lists no voices, so every character is read by its default."),
        h.div.class(cn("flex flex-col gap-3")).children(
          ...named(
            speech,
            characters.map(({ name }) => name),
          ).map((name) =>
            VoiceRow(h, name, chosen(name), voices, model.voices[name] !== undefined),
          ),
        ),
      ),
    h.div
      .class(cn("flex items-center justify-end gap-2"))
      .children(
        Note(h, model.error, "error"),
        Note(h, model.status),
        h.button
          .class(quietButton)
          .attr("type", "button")
          .disabled(!dirty(model))
          .on("click", SpeechMessage.ClickedDiscard())
          .children("Discard"),
        h.button
          .class(saveButton)
          .attr("type", "button")
          .disabled(!dirty(model))
          .on("click", SpeechMessage.ClickedSave())
          .children("Save speech"),
      ),
  );
});

/** The settings tab for speech: what is read aloud, how it is shaped, and in which voice. */
export const SpeechNoDeps = SpeechDef.make({
  init: () => empty,
  update: {
    PickedProvider: ($, { provider }) => $.evolve({ provider, status: "" }),
    UpdatedOpenAi: ($, { key, value }) =>
      $.evolve({ openai: (openai) => ({ ...openai, [key]: value }), status: "" }),
    ToggledSetting: ($, { key, on }) =>
      $.evolve({ flags: (flags) => ({ ...flags, [key]: on }), status: "" }),
    UpdatedRate: ($, { rate }) => $.evolve({ rate, status: "" }),
    UpdatedPitch: ($, { pitch }) => $.evolve({ pitch, status: "" }),
    PickedVoice: ($, { name, voice }) =>
      $.evolve({ voices: (voices) => ({ ...voices, [name]: voice }), status: "" }),
    ClickedSave: ($) =>
      $.evolve({ status: "", error: "" }).run(
        SaveSpeech.make({
          settings: saved(read(orUndefined($.queries.speech)), $.model),
        }),
      ),
    ClickedDiscard: ($) => $.set(empty),
    SucceededSave: ($) => $.set({ ...empty, status: "Saved." }),
    FailedSave: ($, { reason }) => $.evolve({ error: reason }),
  },
  view,
});

export const Speech = SpeechNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ReadSpeech.layer, ListCharacters.layer, SaveSpeech.layer, ListVoices.layer).pipe(
      Layer.provide(Layer.mergeAll(Taverne.layer(), Speaker.layer)),
    ),
  ),
);
