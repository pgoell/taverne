import { assert, describe, it } from "@effect/vitest";
import { Effect, Fiber, Stream } from "effect";
import { TestClock } from "effect/testing";
import type { Message } from "../../messages/Message.ts";
import type { Reply } from "../../messages/reply/Pending.ts";
import { arrived } from "./Narrator.ts";
import {
  autoSpoken,
  chunks,
  DEFAULT_VOICE,
  DISABLED_VOICE,
  grown,
  narrate,
  quoted,
  read,
  type Speech,
  silent,
  spokenText,
  voiceFor,
} from "./narrate.ts";

import { type Voice, type Voices, voicesOf } from "./Speaker.ts";

const shaped = (fields: Partial<Speech>): Speech => ({ ...silent, ...fields });

describe("narrate", () => {
  it("reads the text as it stands, with the blank space collapsed", () => {
    assert.strictEqual(narrate("Hello\n\n  there", silent), "Hello there");
  });

  it("takes the asterisks out but keeps what they held", () => {
    assert.strictEqual(narrate("*She waves.* Hello.", silent), "She waves. Hello.");
  });

  it("keeps the asterisks when it is told to pass them", () => {
    assert.strictEqual(
      narrate("*She waves.* Hello.", shaped({ passAsterisks: true })),
      "*She waves.* Hello.",
    );
  });

  it("drops what the asterisks hold when only the dialogue is read", () => {
    assert.strictEqual(
      narrate("*She waves.* Hello. *She leaves.", shaped({ dialoguesOnly: true })),
      "Hello.",
    );
  });

  it("drops a fenced code block, with either fence", () => {
    assert.strictEqual(
      narrate("Try\n```js\nlet a = 1\n```\nthen stop.", shaped({ skipCodeblocks: true })),
      "Try then stop.",
    );
    assert.strictEqual(
      narrate("Try\n~~~\nlet a = 1\n~~~\nthen stop.", shaped({ skipCodeblocks: true })),
      "Try then stop.",
    );
  });

  it("keeps a code block when it is not told to skip one", () => {
    assert.strictEqual(narrate("Try\n```js\nlet a = 1\n```", silent), "Try ```js let a = 1 ```");
  });

  it("drops a tag and everything up to its close", () => {
    assert.strictEqual(
      narrate("Before <think>hidden thoughts</think> after.", shaped({ skipTags: true })),
      "Before after.",
    );
  });

  it("reads only what stands inside quotes, joined", () => {
    assert.strictEqual(
      narrate('She waves. "Hello." Then she adds "and goodbye."', shaped({ quotedOnly: true })),
      '"Hello." ... "and goodbye."',
    );
  });

  it("reads the whole text when quoted only finds no quotes", () => {
    assert.strictEqual(narrate("She waves.", shaped({ quotedOnly: true })), "She waves.");
  });

  it("drops an embedded picture", () => {
    assert.strictEqual(narrate("Look ![a cat](/user/images/cat.png) now", silent), "Look now");
  });

  it("shapes in SillyTavern's order, so a quote inside a code block is gone first", () => {
    assert.strictEqual(
      narrate(
        '```\n"not this"\n```\n*waves* "say this"',
        shaped({ skipCodeblocks: true, quotedOnly: true }),
      ),
      '"say this"',
    );
  });
});

describe("quoted", () => {
  it("keeps the outermost pair and everything nested in it", () => {
    assert.strictEqual(
      quoted('He said "she said „inner“ here" and left'),
      '"she said „inner“ here"',
    );
  });

  it("follows each pair's own closer", () => {
    assert.strictEqual(
      quoted("Er sagte „hallo“ und «bonjour» und 「こんにちは」"),
      "„hallo“ ... «bonjour» ... 「こんにちは」",
    );
  });

  it("leaves out a quote that never closes", () => {
    assert.strictEqual(quoted('"closed" and "never'), '"closed"');
  });
});

describe("chunks", () => {
  it("leaves a short text whole", () => {
    assert.deepStrictEqual(chunks("Hello there."), ["Hello there."]);
  });

  it("breaks a long text at a sentence mark past the halfway point", () => {
    const pieces = chunks(`${"a".repeat(14)}. ${"b".repeat(20)}`, 20);
    assert.deepStrictEqual(pieces, [`${"a".repeat(14)}.`, ` ${"b".repeat(20)}`]);
  });

  it("covers the whole text however it breaks", () => {
    const text = `${"word ".repeat(200)}end.`;
    assert.strictEqual(chunks(text).join(""), text);
  });
});

describe("voiceFor", () => {
  it("gives the voice the map names for the character", () => {
    assert.deepStrictEqual(voiceFor({ Ada: "Alice" }, "Ada"), { kind: "voice", name: "Alice" });
  });

  it("follows a default entry to the voice named under it", () => {
    assert.deepStrictEqual(voiceFor({ Ada: DEFAULT_VOICE, [DEFAULT_VOICE]: "Daniel" }, "Ada"), {
      kind: "voice",
      name: "Daniel",
    });
  });

  it("keeps a character quiet when the map disables it, through a default entry too", () => {
    assert.deepStrictEqual(voiceFor({ Ada: DISABLED_VOICE }, "Ada"), { kind: "silent" });
    assert.deepStrictEqual(
      voiceFor({ Ada: DEFAULT_VOICE, [DEFAULT_VOICE]: DISABLED_VOICE }, "Ada"),
      { kind: "silent" },
    );
  });

  it("falls back to the browser's own voice for a character the map does not hold", () => {
    assert.deepStrictEqual(voiceFor({ Bob: "Alice" }, "Ada"), { kind: "default" });
    assert.deepStrictEqual(voiceFor({ Ada: DEFAULT_VOICE }, "Ada"), { kind: "default" });
    assert.deepStrictEqual(voiceFor({}, "Ada"), { kind: "default" });
  });
});

describe("read", () => {
  it("takes every setting at SillyTavern's default where the server sent none", () => {
    assert.deepStrictEqual(read(undefined), silent);
    assert.deepStrictEqual(read({}), silent);
  });

  it("takes the System provider's voices, rate and pitch", () => {
    const speech = read({
      enabled: true,
      skip_tags: true,
      System: { voiceMap: { Ada: "Alice" }, rate: 1.25, pitch: 0.75 },
    });
    assert.strictEqual(speech.enabled, true);
    assert.strictEqual(speech.skipTags, true);
    assert.strictEqual(speech.autoGeneration, true);
    assert.deepStrictEqual(speech.voiceMap, { Ada: "Alice" });
    assert.strictEqual(speech.rate, 1.25);
    assert.strictEqual(speech.pitch, 0.75);
  });

  it("reads a null the server sends for a key it holds nothing for as the default", () => {
    assert.deepStrictEqual(read({ skip_tags: null, System: null }), silent);
  });
});

describe("spokenText", () => {
  it("reads the message itself unless the translation is asked for", () => {
    assert.strictEqual(spokenText("Hallo", "Hello", silent), "Hallo");
    assert.strictEqual(spokenText("Hallo", "Hello", shaped({ translatedOnly: true })), "Hello");
    assert.strictEqual(spokenText("Hallo", null, shaped({ translatedOnly: true })), "Hallo");
  });
});

describe("autoSpoken", () => {
  const translated = shaped({ translatedOnly: true });

  it("reads the message itself while only the translation is not asked for", () => {
    assert.strictEqual(autoSpoken("Hallo", null, silent), "Hallo");
    assert.strictEqual(autoSpoken("Hallo", "Hello", silent), "Hallo");
  });

  it("reads the translation where the message carries one", () => {
    assert.strictEqual(autoSpoken("Hallo", "Hello", translated), "Hello");
  });

  it("passes over a message that carries none rather than reading its own words", () => {
    assert.strictEqual(autoSpoken("Hallo", null, translated), null);
    assert.strictEqual(autoSpoken("Hallo", "", translated), null);
  });
});

describe("grown", () => {
  it("puts what was heard at the end of the draft, one space between", () => {
    assert.strictEqual(grown("", "  Hello there "), "Hello there");
    assert.strictEqual(grown("Hello ", "there"), "Hello there");
    assert.strictEqual(grown("Hello\n", "there"), "Hello there");
  });

  it("leaves the draft as it was when nothing was heard", () => {
    assert.strictEqual(grown("Hello ", "   "), "Hello ");
  });
});

describe("arrived", () => {
  const reply = (
    revision: string | null,
    streamed: Message,
    earlier: ReadonlyArray<Message> = [],
  ): Reply => ({
    user: null,
    earlier,
    streamed,
    done: true,
    base: 2,
    from: "r1",
    last: revision,
    revision,
    auto: false,
  });

  it("reads a reply once it has been saved, named by the revision", () => {
    assert.deepStrictEqual(arrived(reply("r2", { name: "Ada", mes: "Hello." })), {
      turns: [{ text: "Hello.", name: "Ada", display: null }],
      token: "r2",
    });
  });

  it("carries the translation a turn holds, for narrate_translated_only", () => {
    const streamed = { name: "Ada", mes: "Hallo.", extra: { display_text: "Hello." } };
    assert.deepStrictEqual(arrived(reply("r4", streamed)), {
      turns: [{ text: "Hallo.", name: "Ada", display: "Hello." }],
      token: "r4",
    });
  });

  it("reads every turn of a group's round, each without its speaker's name", () => {
    const ada = { name: "Ada", mes: "Ada: First.", original_avatar: "ada.png" };
    const silent = { name: "Bob", mes: "", original_avatar: "bob.png" };
    const cleo = { name: "Cleo", mes: "Cleo: Last.", original_avatar: "cleo.png" };
    assert.deepStrictEqual(arrived(reply("r3", cleo, [ada, silent])), {
      turns: [
        { text: "First.", name: "Ada", display: null },
        { text: "Last.", name: "Cleo", display: null },
      ],
      token: "r3",
    });
  });

  it("reads nothing while a reply is still arriving, or when there is none", () => {
    assert.strictEqual(arrived(reply(null, { name: "Ada", mes: "Hel" })), null);
    assert.strictEqual(arrived(null), null);
  });
});

describe("voicesOf", () => {
  /** A browser that ships `loaded` only once it has fired `voiceschanged`. */
  const browser = (loaded: ReadonlyArray<Voice>) => {
    const listeners: Array<() => void> = [];
    let held: ReadonlyArray<Voice> = [];
    return {
      fill: () => {
        held = loaded;
        for (const listener of listeners) listener();
      },
      listeners,
      synthesis: {
        getVoices: () => held,
        addEventListener: (_event, listener) => {
          listeners.push(listener);
        },
        removeEventListener: (_event, listener) => {
          listeners.splice(listeners.indexOf(listener), 1);
        },
      } satisfies Voices,
    };
  };

  const alice: Voice = { name: "Alice", lang: "en-GB" };
  const daniel: Voice = { name: "Daniel", lang: "de-DE" };

  it.effect("answers the voices again once the browser has loaded them", () =>
    Effect.gen(function* () {
      const offering = browser([alice, daniel]);
      const fiber = yield* voicesOf(offering.synthesis).pipe(
        Stream.take(2),
        Stream.runCollect,
        Effect.forkChild,
      );

      yield* TestClock.adjust("200 millis");
      offering.fill();
      yield* TestClock.adjust("1 milli");

      assert.deepStrictEqual(yield* Fiber.join(fiber), [[], [daniel, alice]]);
    }),
  );

  it.effect("listens while the list is read and stops once nothing does", () =>
    Effect.gen(function* () {
      const offering = browser([alice]);
      const fiber = yield* voicesOf(offering.synthesis).pipe(
        Stream.take(2),
        Stream.runCollect,
        Effect.forkChild,
      );

      yield* TestClock.adjust("200 millis");
      assert.strictEqual(offering.listeners.length, 1);
      offering.fill();
      yield* TestClock.adjust("1 milli");
      yield* Fiber.join(fiber);

      assert.deepStrictEqual(offering.listeners, []);
    }),
  );
});
