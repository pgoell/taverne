import { assert, describe, it } from "@effect/vitest";
import { Arbitrary, Effect, Layer, Schema } from "effect";
import { HttpClient, HttpClientResponse } from "effect/http";
import * as Generated from "./generated.ts";
import { Taverne, type Upload, type Uploads, uploadOf } from "./Taverne.ts";

interface Case {
  readonly name: keyof Uploads;
  readonly upload: Upload;
  readonly call: (uploads: Uploads, upload: Upload) => Effect.Effect<unknown, unknown>;
  readonly method: string;
  readonly url: string;
  readonly answer?: Schema.Codec<unknown, unknown>;
}

const png: Upload = { bytes: new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]), type: "image/png" };

const cases: ReadonlyArray<Case> = [
  {
    name: "importCharacter",
    upload: { bytes: png.bytes, type: "application/octet-stream" },
    call: (uploads, upload) => uploads.importCharacter(upload),
    method: "POST",
    url: "/api/characters/import",
    answer: Generated.ImportCharacter201,
  },
  {
    name: "importChat",
    upload: {
      bytes: new TextEncoder().encode('{"user_name":"Ada"}\n{"mes":"Hi","name":"Ada"}\n'),
      type: "application/jsonl",
    },
    call: (uploads, upload) => uploads.importChat("Mira", upload),
    method: "POST",
    url: "/api/characters/Mira/imports",
    answer: Generated.ImportChat201,
  },
  {
    name: "replacePicture",
    upload: png,
    call: (uploads, upload) =>
      uploads.replacePicture("Mira", upload, { x: 1, y: 2, width: 30, height: 40 }),
    method: "PUT",
    url: "/api/characters/Mira/picture?x=1&y=2&width=30&height=40",
  },
  {
    name: "replacePersonaPicture",
    upload: png,
    call: (uploads, upload) => uploads.replacePersonaPicture("ada.png", upload),
    method: "PUT",
    url: "/api/personas/ada.png/picture",
  },
  {
    name: "uploadBackground",
    upload: { bytes: new Uint8Array([255, 216, 255]), type: "image/jpeg" },
    call: (uploads, upload) => uploads.uploadBackground("night sky.jpg", upload),
    method: "PUT",
    url: "/api/backgrounds/night%20sky.jpg",
    answer: Generated.UploadBackground200,
  },
  {
    name: "addFile",
    upload: { bytes: new TextEncoder().encode("notes"), type: "text/markdown" },
    call: (uploads, upload) => uploads.addFile("notes & more.md", upload),
    method: "POST",
    url: "/api/user/files?name=notes+%26+more.md",
    answer: Generated.AddFile201,
  },
  {
    name: "addMedia",
    upload: png,
    call: (uploads, upload) => uploads.addMedia("Mira", upload),
    method: "POST",
    url: "/api/user/images/Mira",
    answer: Generated.AddMedia201,
  },
  {
    name: "importWorkspace",
    upload: { bytes: new Uint8Array([80, 75, 5, 6]), type: "application/zip" },
    call: (uploads, upload) => uploads.importWorkspace(upload),
    method: "POST",
    url: "/api/workspace/import",
    answer: Generated.ImportWorkspace200,
  },
];

interface Seen {
  method?: string;
  url?: string;
  contentType?: string | undefined;
  body?: Uint8Array | undefined;
}

const fakeServer = (answer: string | null, seen: Seen) =>
  Layer.succeed(
    HttpClient.HttpClient,
    HttpClient.make((request, url) =>
      Effect.sync(() => {
        seen.method = request.method;
        seen.url = `${url.pathname}${url.search}`;
        seen.contentType = request.body._tag === "Empty" ? undefined : request.body.contentType;
        seen.body = request.body._tag === "Uint8Array" ? request.body.body : undefined;
        const headers: Record<string, string> =
          answer === null ? {} : { "content-type": "application/json" };
        return HttpClientResponse.fromWeb(
          request,
          new Response(answer, { status: answer === null ? 204 : 200, headers }),
        );
      }),
    ),
  );

describe("Taverne.upload", () => {
  for (const sent of cases) {
    it.effect(
      `${sent.name} sends the file as ${sent.upload.type} to ${sent.method} ${sent.url}`,
      () =>
        Effect.gen(function* () {
          const expected =
            sent.answer === undefined
              ? undefined
              : (yield* Arbitrary.sampleEffect(Arbitrary.schema(sent.answer), {
                  count: 1,
                  size: 4,
                  seed: sent.name,
                }))[0];
          const answer =
            sent.answer === undefined
              ? null
              : JSON.stringify(Schema.encodeSync(sent.answer)(expected));
          const seen: Seen = {};
          const result = yield* Effect.gen(function* () {
            const taverne = yield* Taverne;
            return yield* sent.call(taverne.upload, sent.upload);
          }).pipe(
            Effect.provide(
              Taverne.layer("http://taverne.test").pipe(Layer.provide(fakeServer(answer, seen))),
            ),
          );

          assert.strictEqual(seen.method, sent.method);
          assert.strictEqual(seen.url, sent.url);
          assert.strictEqual(seen.contentType, sent.upload.type);
          assert.deepStrictEqual(seen.body, sent.upload.bytes);
          assert.deepStrictEqual(result, expected);
        }),
    );
  }

  it.effect("takes a file's bytes and its own media type", () =>
    Effect.gen(function* () {
      const typed = yield* uploadOf(new Blob([Uint8Array.from(png.bytes)], { type: "image/png" }));
      assert.strictEqual(typed.type, "image/png");
      assert.deepStrictEqual(typed.bytes, png.bytes);
    }),
  );

  for (const type of [
    "",
    "text/plain;charset=utf-8",
    "multipart/form-data",
    "application/x-www-form-urlencoded",
  ]) {
    it.effect(
      `sends a file typed ${JSON.stringify(type)} as octet-stream, which the server takes`,
      () =>
        Effect.gen(function* () {
          const seen: Seen = {};
          yield* Effect.gen(function* () {
            const taverne = yield* Taverne;
            return yield* taverne.upload.replacePicture("Mira", { bytes: png.bytes, type });
          }).pipe(
            Effect.provide(
              Taverne.layer("http://taverne.test").pipe(Layer.provide(fakeServer(null, seen))),
            ),
          );
          assert.strictEqual(seen.contentType, "application/octet-stream");
        }),
    );
  }
  it.effect("always sends workspace archive imports as application/zip", () =>
    Effect.gen(function* () {
      const seen: Seen = {};
      const answer = JSON.stringify({ imported: 2, skipped: 1, bytes: 128 });
      const report = yield* Effect.gen(function* () {
        const taverne = yield* Taverne;
        return yield* taverne.upload.importWorkspace({
          bytes: new Uint8Array([80, 75, 5, 6]),
          type: "",
        });
      }).pipe(
        Effect.provide(
          Taverne.layer("http://taverne.test").pipe(Layer.provide(fakeServer(answer, seen))),
        ),
      );
      assert.strictEqual(seen.method, "POST");
      assert.strictEqual(seen.url, "/api/workspace/import");
      assert.strictEqual(seen.contentType, "application/zip");
      assert.deepStrictEqual(report, { imported: 2, skipped: 1, bytes: 128 });
    }),
  );
});
