import { assert, describe, it } from "@effect/vitest";
import { Effect, Layer } from "effect";
import { HttpClient, type HttpClientRequest, HttpClientResponse } from "effect/http";
import { afterEach, beforeEach, vi } from "vitest";
import { reportSessionExpired, SESSION_EXPIRED_MESSAGE } from "../../../../api/Taverne.ts";
import { type Said, Speaker } from "./Speaker.ts";

const said: Said = { text: "Hello.", voice: "alloy", rate: 1, pitch: 1, server: true };

const saying = (respond: () => Response) => {
  const sent: Array<HttpClientRequest.HttpClientRequest> = [];
  const http = Layer.succeed(
    HttpClient.HttpClient,
    HttpClient.make((request) =>
      Effect.sync(() => {
        sent.push(request);
        return HttpClientResponse.fromWeb(request, respond());
      }),
    ),
  );
  const run = Effect.flatMap(Speaker, (speaker) => speaker.say(said)).pipe(
    Effect.provide(Speaker.layer.pipe(Layer.provide(http))),
  );
  return { run, sent };
};

const sound = () =>
  new Response(new Uint8Array([1, 2, 3]), { headers: { "content-type": "audio/mpeg" } });

describe("a server voice", () => {
  const blobs: Array<Blob> = [];
  const revoked: Array<string> = [];
  let plays = true;

  beforeEach(() => {
    blobs.length = 0;
    revoked.length = 0;
    plays = true;
    vi.spyOn(URL, "createObjectURL").mockImplementation((blob) => {
      if (blob instanceof Blob) blobs.push(blob);
      return "blob:speech";
    });
    vi.spyOn(URL, "revokeObjectURL").mockImplementation((url) => {
      revoked.push(url);
    });
    vi.stubGlobal("location", { origin: "http://taverne.test", pathname: "/" });
    vi.stubGlobal(
      "Audio",
      class {
        onended: (() => void) | null = null;
        onerror: (() => void) | null = null;
        pause() {}
        async play() {
          if (!plays) throw new Error("NotAllowedError");
          queueMicrotask(() => this.onended?.());
        }
      },
    );
  });

  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    reportSessionExpired(false);
  });

  it.effect("plays what the server synthesized and lets go of it", () =>
    Effect.gen(function* () {
      const { run, sent } = saying(sound);
      yield* run;
      assert.deepStrictEqual(
        sent.map(({ method, url }) => [method, url]),
        [["POST", "/api/speech"]],
      );
      assert.deepStrictEqual(
        blobs.map(({ size, type }) => [size, type]),
        [[3, "audio/mpeg"]],
      );
      assert.deepStrictEqual(revoked, ["blob:speech"]);
    }),
  );

  it.effect("fails with the server's reason", () =>
    Effect.gen(function* () {
      const { run } = saying(() =>
        Response.json({ error: { code: "upstream", message: "no such voice" } }, { status: 502 }),
      );
      assert.strictEqual(yield* Effect.flip(run), "no such voice");
      assert.deepStrictEqual(blobs, []);
    }),
  );

  it.effect("says when the session expired", () =>
    Effect.gen(function* () {
      const { run } = saying(
        () => new Response("<html></html>", { headers: { "content-type": "text/html" } }),
      );
      assert.strictEqual(yield* Effect.flip(run), SESSION_EXPIRED_MESSAGE);
    }),
  );

  it.effect("fails when the browser refuses to play, and still lets go of the sound", () =>
    Effect.gen(function* () {
      plays = false;
      const { run } = saying(sound);
      assert.strictEqual(yield* Effect.flip(run), "The browser could not play the speech.");
      assert.deepStrictEqual(revoked, ["blob:speech"]);
    }),
  );
});
