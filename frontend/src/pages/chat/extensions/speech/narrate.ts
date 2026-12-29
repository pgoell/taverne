import type { Speech_Settings } from "../../../../api/generated.ts";

/**
 * The speech settings as the chat reads them, every key at SillyTavern's
 * default where the server sent none. The names are taverne's; the server
 * keeps them under SillyTavern's own in `extension_settings.tts`.
 */
export interface OpenAiSpeech {
  readonly url: string;
  readonly model: string;
  readonly voice: string;
  readonly voiceMap: Readonly<Record<string, string>>;
}

export interface Speech {
  readonly enabled: boolean;
  /** Which provider speaks: `System` (browser) or `OpenAI` (server `/audio/speech`). */
  readonly provider: string;
  readonly autoGeneration: boolean;
  readonly narrateUser: boolean;
  readonly quotedOnly: boolean;
  readonly dialoguesOnly: boolean;
  readonly translatedOnly: boolean;
  readonly passAsterisks: boolean;
  readonly skipCodeblocks: boolean;
  readonly skipTags: boolean;
  readonly voiceMap: Readonly<Record<string, string>>;
  readonly rate: number;
  readonly pitch: number;
  readonly openai: OpenAiSpeech;
}

/** The provider whose voices are the browser's own. */
export const SYSTEM = "System";

/** Server-side OpenAI-compatible `/audio/speech` provider. */
export const OPENAI = "OpenAI Compatible";

/** The voice map entry that sends a character to whatever voice is named under it. */
export const DEFAULT_VOICE = "[Default Voice]";

/** The voice map entry that keeps a character quiet. */
export const DISABLED_VOICE = "disabled";

/** What the settings hold before the user has touched them. */
export const silent: Speech = {
  enabled: false,
  provider: SYSTEM,
  autoGeneration: true,
  narrateUser: false,
  quotedOnly: false,
  dialoguesOnly: false,
  translatedOnly: false,
  passAsterisks: false,
  skipCodeblocks: false,
  skipTags: false,
  voiceMap: {},
  rate: 1,
  pitch: 1,
  openai: {
    url: "https://api.openai.com/v1/audio/speech",
    model: "tts-1",
    voice: "alloy",
    voiceMap: {},
  },
};

const readOpenAi = (openai: Speech_Settings["OpenAI Compatible"] | undefined): Speech["openai"] => {
  const voiceMap = openai?.voiceMap ?? silent.openai.voiceMap;
  return {
    url: openai?.provider_endpoint ?? silent.openai.url,
    model: openai?.model ?? silent.openai.model,
    voice: voiceMap[DEFAULT_VOICE] || silent.openai.voice,
    voiceMap,
  };
};

/** The settings the server sent, each key it left out at its default. */
export const read = (settings: Speech_Settings | undefined): Speech => ({
  enabled: settings?.enabled ?? silent.enabled,
  provider: settings?.currentProvider ?? silent.provider,
  autoGeneration: settings?.auto_generation ?? silent.autoGeneration,
  narrateUser: settings?.narrate_user ?? silent.narrateUser,
  quotedOnly: settings?.narrate_quoted_only ?? silent.quotedOnly,
  dialoguesOnly: settings?.narrate_dialogues_only ?? silent.dialoguesOnly,
  translatedOnly: settings?.narrate_translated_only ?? silent.translatedOnly,
  passAsterisks: settings?.pass_asterisks ?? silent.passAsterisks,
  skipCodeblocks: settings?.skip_codeblocks ?? silent.skipCodeblocks,
  skipTags: settings?.skip_tags ?? silent.skipTags,
  voiceMap: settings?.System?.voiceMap ?? silent.voiceMap,
  rate: settings?.System?.rate ?? silent.rate,
  pitch: settings?.System?.pitch ?? silent.pitch,
  openai: readOpenAi(settings?.["OpenAI Compatible"]),
});

/**
 * The quote pairs `quoted` matches, as SillyTavern's `joinQuotedBlocks` lists
 * them: typographic, French, Japanese and the symmetric ones
 * (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/tts/index.js>).
 */
const CLOSERS = new Map<string, string>([
  ["„", "“"],
  ["“", "”"],
  ["«", "»"],
  ["»", "«"],
  ["‘", "’"],
  ["‚", "‘"],
  ["「", "」"],
  ["『", "』"],
  ['"', '"'],
  ["＂", "＂"],
]);

/** What joins two quoted blocks, which is the `System` provider's separator. */
const SEPARATOR = " ... ";

/**
 * Every outermost quoted block, quotes and all, joined. A quote never closed
 * is left out, and a text with no quote at all is answered whole, as
 * SillyTavern answers it.
 */
export const quoted = (text: string): string => {
  const blocks: Array<string> = [];
  const open: Array<{ readonly close: string; readonly start: number }> = [];
  for (let at = 0; at < text.length; at += 1) {
    const char = text[at];
    if (char === undefined) continue;
    const top = open[open.length - 1];
    if (top !== undefined && char === top.close) {
      open.pop();
      if (open.length === 0) blocks.push(text.slice(top.start, at + 1));
      continue;
    }
    const close = CLOSERS.get(char);
    if (close !== undefined) open.push({ close, start: at });
  }
  return blocks.length === 0 ? text : blocks.join(SEPARATOR);
};

/**
 * The text a message is read as: code blocks, tags and asterisks taken out,
 * quotes kept alone, embedded pictures dropped and the blank space collapsed,
 * in the order SillyTavern's `processTtsQueue` does it.
 */
export const narrate = (text: string, speech: Speech): string => {
  let said = text;
  if (speech.skipCodeblocks) {
    said = said.replace(/```.*?```/gs, "").trim();
    said = said.replace(/~~~.*?~~~/gs, "").trim();
  }
  if (speech.skipTags) {
    said = said.replace(/<.*?>[\s\S]*?<\/.*?>/g, "").trim();
  }
  if (!speech.passAsterisks) {
    said = speech.dialoguesOnly
      ? said.replace(/\*[^*]*?(\*|$)/g, "").trim()
      : said.replaceAll("*", "").trim();
  }
  if (speech.quotedOnly) said = quoted(said);
  return said
    .replace(/!\[.*?]\([^)]*\)/g, "")
    .replace(/\s+/g, " ")
    .trim();
};

/** How long a piece given to the browser at once may be. */
const CHUNK = 200;

/**
 * The text cut into pieces the browser speaks one after another. Chrome cuts
 * a long utterance short, which SillyTavern's `speechUtteranceChunker` works
 * around the same way: break at a sentence mark past the halfway point, else
 * at a space, else at the limit.
 */
export const chunks = (text: string, limit: number = CHUNK): ReadonlyArray<string> => {
  const pattern = new RegExp(
    `^[\\s\\S]{${Math.floor(limit / 2)},${limit}}[.!?,]|^[\\s\\S]{1,${limit}}$|^[\\s\\S]{1,${limit}} `,
  );
  const pieces: Array<string> = [];
  let rest = text;
  while (rest.length > 0) {
    const piece = pattern.exec(rest)?.[0];
    if (piece === undefined || piece.length === 0) {
      pieces.push(rest);
      break;
    }
    pieces.push(piece);
    rest = rest.slice(piece.length);
  }
  return pieces.filter((piece) => piece.trim() !== "");
};

/** Which voice reads for a character. */
export type Chosen =
  /** The voice of that name, where the browser has it. */
  | { readonly kind: "voice"; readonly name: string }
  /** Whatever voice the browser reads with by itself, because the map names none. */
  | { readonly kind: "default" }
  /** Nothing: the map says this character stays quiet. */
  | { readonly kind: "silent" };

/**
 * The voice the map gives `name`. An entry of `[Default Voice]` is followed to
 * the entry of that name, `disabled` keeps the character quiet, and a name the
 * map does not hold is read by the browser's own voice rather than refused.
 */
export const voiceFor = (voiceMap: Readonly<Record<string, string>>, name: string): Chosen => {
  const held = voiceMap[name];
  const entry = held === DEFAULT_VOICE ? voiceMap[DEFAULT_VOICE] : held;
  if (entry === DISABLED_VOICE) return { kind: "silent" };
  if (entry === undefined || entry === "") return { kind: "default" };
  return { kind: "voice", name: entry };
};

/**
 * Which of a message's texts is read: the translation another extension wrote
 * into `extra.display_text` where there is one and the settings ask for it,
 * else the message as the model wrote it.
 */
export const spokenText = (mes: string, display: string | null, speech: Speech): string =>
  speech.translatedOnly ? (display ?? mes) : mes;

/**
 * Which of a message's texts auto narration reads, or nothing where it reads
 * none. With `narrate_translated_only` on, a message that carries no
 * translation is passed over rather than read in its own words, which is what
 * SillyTavern's `moduleWorker` does before it queues one
 * (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/tts/index.js>).
 * A reading the person asks for by hand falls back to the message itself, so
 * it goes through [`spokenText`] instead.
 */
export const autoSpoken = (mes: string, display: string | null, speech: Speech): string | null => {
  if (!speech.translatedOnly) return mes;
  return display === null || display === "" ? null : display;
};

/**
 * The draft with what the microphone just heard at its end, one space between.
 * An empty draft takes the words alone, and empty words leave the draft as it
 * was, so a false start types nothing.
 */
export const grown = (draft: string, heard: string): string => {
  const words = heard.trim();
  const kept = draft.replace(/\s+$/, "");
  return kept === "" ? words : words === "" ? draft : `${kept} ${words}`;
};
