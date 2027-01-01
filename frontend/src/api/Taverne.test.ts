import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { assert, describe, it } from "@effect/vitest";
import { Arbitrary, Effect, Fiber, Layer, Predicate, Schema, Stream } from "effect";
import {
  HttpClient,
  HttpClientError,
  type HttpClientRequest,
  HttpClientResponse,
} from "effect/http";
import { TestClock } from "effect/testing";
import * as Generated from "./generated.ts";
import {
  authExpired,
  connectionLost,
  explain,
  isAuthFailureResponse,
  probeHealth,
  reportSessionExpired,
  SESSION_EXPIRED_MESSAGE,
  Taverne,
} from "./Taverne.ts";

interface Parameter {
  readonly name: string;
  readonly in: string;
  readonly schema?: { readonly type?: string | ReadonlyArray<string> };
}

interface Operation {
  readonly operationId: string;
  readonly parameters?: ReadonlyArray<Parameter>;
  readonly responses: Record<string, { readonly content?: Record<string, unknown> }>;
}

const document: { readonly paths: Record<string, Record<string, Operation>> } = JSON.parse(
  readFileSync(new URL("../../../openapi.json", import.meta.url), "utf8"),
);

const operations = Object.entries(document.paths).flatMap(([path, methods]) =>
  Object.entries(methods).map(([method, operation]) => ({ path, method, operation })),
);

const pascal = (name: string) => name.charAt(0).toUpperCase() + name.slice(1);

const schemaNamed = (name: string): Schema.Codec<unknown, unknown> | undefined => {
  const found: unknown = Reflect.get(Generated, name);
  return Schema.isSchema(found) ? (found as Schema.Codec<unknown, unknown>) : undefined;
};

const sample = (schema: Schema.Codec<unknown, unknown>, seed: string) =>
  Arbitrary.sampleEffect(Arbitrary.schema(schema), { count: 1, size: 4, seed }).pipe(
    Effect.map((values) => values[0]),
  );

const pathValue = (parameter: Parameter) =>
  parameter.schema?.type === "integer" ? 3 : `${parameter.name} with/odd?chars`;

const firstSuccess = (operation: Operation) =>
  Object.entries(operation.responses).find(([status]) => status.startsWith("2"));

const eventName = (data: unknown) =>
  Predicate.hasProperty(data, "type") && Predicate.isString(data.type) ? data.type : "message";

const streams = (operation: Operation) =>
  Object.values(operation.responses).some(
    (response) => response.content?.["text/event-stream"] !== undefined,
  );

/** What the fake server answers for an operation, and what the client should hand back. */
const answer = Effect.fnUntraced(function* (operation: Operation, seed: string) {
  const success = firstSuccess(operation);
  assert.isDefined(success, `${operation.operationId} has no 2xx answer`);
  const [status, response] = success;
  const types = Object.keys(response.content ?? {});
  const named = schemaNamed(`${pascal(operation.operationId)}${status}`);
  if (types.includes("text/event-stream")) {
    const events = Schema.Array(
      schemaNamed(`${pascal(operation.operationId)}${status}Sse`) ?? Schema.Never,
    );
    const sampled = yield* sample(events, seed);
    const body = Schema.encodeSync(events)(sampled as ReadonlyArray<unknown>)
      .map((event) => `event: ${eventName(event)}\ndata: ${JSON.stringify(event)}\n\n`)
      .join("");
    return { status: 200, type: "text/event-stream", body, expected: sampled };
  }
  if (types.length === 0) return { status: Number(status), type: undefined, body: null };
  if (named === undefined || types.some((type) => type !== "application/json")) {
    const bytes = new Uint8Array([137, 80, 78, 71]);
    return { status: Number(status), type: types[0], body: bytes, expected: bytes };
  }
  const value = yield* sample(named, seed);
  const body = JSON.stringify(Schema.encodeSync(named)(value));
  return { status: Number(status), type: "application/json", body, expected: value };
});

/** The arguments a call takes: the path's values in order, then its options. */
const call = Effect.fnUntraced(function* (operation: Operation, seed: string) {
  const name = pascal(operation.operationId);
  const inPath = (operation.parameters ?? []).filter((parameter) => parameter.in === "path");
  const options: Record<string, unknown> = {};
  const payload = schemaNamed(`${name}RequestJson`);
  if (payload !== undefined) {
    options.payload = Schema.encodeSync(payload)(yield* sample(payload, seed));
  }
  const params = schemaNamed(`${name}Params`);
  if (params !== undefined) {
    options.params = Schema.encodeSync(params)(yield* sample(params, seed));
  }
  return { args: [...inPath.map(pathValue), options], payload: options.payload };
});

const expectedPath = (template: string, operation: Operation) =>
  (operation.parameters ?? [])
    .filter((parameter) => parameter.in === "path")
    .reduce(
      (path, parameter) =>
        path.replace(`{${parameter.name}}`, encodeURIComponent(String(pathValue(parameter)))),
      template,
    );

interface Seen {
  method?: string;
  path?: string;
  body?: unknown;
  contentType?: string | undefined;
}

const fakeServer = (reply: Effect.Success<ReturnType<typeof answer>>, seen: Seen) =>
  Layer.succeed(
    HttpClient.HttpClient,
    HttpClient.make((request, url) =>
      Effect.sync(() => {
        seen.method = request.method;
        seen.path = url.pathname;
        seen.contentType = request.body._tag === "Empty" ? undefined : request.body.contentType;
        seen.body = request.body._tag === "Uint8Array" ? request.body.body : undefined;
        const headers: Record<string, string> =
          reply.type === undefined ? {} : { "content-type": reply.type };
        return HttpClientResponse.fromWeb(
          request,
          new Response(reply.body, { status: reply.status, headers }),
        );
      }),
    ),
  );

const run = (taverne: Generated.TaverneApi, operation: Operation, args: ReadonlyArray<unknown>) => {
  const fn: unknown = Reflect.get(taverne, operation.operationId);
  assert.isFunction(fn, `the client has no ${operation.operationId}`);
  if (streams(operation)) {
    const events = Reflect.apply(
      Reflect.get(taverne, `${operation.operationId}Sse`) as (
        ...a: ReadonlyArray<unknown>
      ) => unknown,
      taverne,
      args,
    ) as Stream.Stream<{ readonly data: unknown }, unknown>;
    return events.pipe(
      Stream.map((event) => event.data),
      Stream.runCollect,
    );
  }
  return Reflect.apply(
    fn as (...a: ReadonlyArray<unknown>) => unknown,
    taverne,
    args,
  ) as Effect.Effect<unknown, unknown>;
};

describe("Taverne", () => {
  for (const { path, method, operation } of operations) {
    it.effect(
      `${operation.operationId} sends ${method.toUpperCase()} ${path} and decodes the answer`,
      () =>
        Effect.gen(function* () {
          const seed = operation.operationId;
          const reply = yield* answer(operation, seed);
          const { args, payload } = yield* call(operation, seed);
          const seen: Seen = {};
          const result = yield* Effect.gen(function* () {
            const taverne = yield* Taverne;
            return yield* run(taverne, operation, args);
          }).pipe(
            Effect.provide(
              Taverne.layer("http://taverne.test").pipe(Layer.provide(fakeServer(reply, seen))),
            ),
          );

          assert.strictEqual(seen.method, method.toUpperCase());
          assert.strictEqual(seen.path, expectedPath(path, operation));
          if (payload !== undefined) {
            assert.strictEqual(seen.contentType, "application/json");
            assert.deepStrictEqual(
              JSON.parse(new TextDecoder().decode(seen.body as Uint8Array)),
              payload,
            );
          }
          if ("expected" in reply) assert.deepStrictEqual(result, reply.expected);
          else assert.isUndefined(result);
        }),
    );
  }

  it("is what the generator makes of openapi.json", () => {
    const generated = execFileSync("bun", ["run", "--silent", "client"], {
      cwd: new URL("../..", import.meta.url),
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
    });
    const checkedIn = readFileSync(new URL("./generated.ts", import.meta.url), "utf8");
    assert.isTrue(
      generated === checkedIn,
      "src/api/generated.ts is out of date with openapi.json. Run `mise run fe:client`.",
    );
  });
});

const answering = (respond: (request: HttpClientRequest.HttpClientRequest) => Response) =>
  Taverne.layer("http://taverne.test").pipe(
    Layer.provide(
      Layer.succeed(
        HttpClient.HttpClient,
        HttpClient.make((request) =>
          Effect.sync(() => HttpClientResponse.fromWeb(request, respond(request))),
        ),
      ),
    ),
  );

const replyFailure = (respond: (request: HttpClientRequest.HttpClientRequest) => Response) =>
  Effect.gen(function* () {
    const taverne = yield* Taverne;
    return yield* taverne
      .replySse("Ada", "c", { payload: { revision: "r", kind: "send", text: "Hi." } })
      .pipe(Stream.runDrain, Effect.flip);
  }).pipe(Effect.provide(answering(respond)));

describe("connectionLost", () => {
  it.effect("tells a reply whose stream dropped from one the server refused", () =>
    Effect.gen(function* () {
      const dropped = yield* replyFailure(
        () =>
          new Response(
            new ReadableStream({
              start: (controller) => {
                controller.enqueue(new TextEncoder().encode('event: text\ndata: {"type":"text"'));
                controller.error(new TypeError("Load failed"));
              },
            }),
            { status: 200, headers: { "content-type": "text/event-stream" } },
          ),
      );
      assert.isTrue(connectionLost(dropped));
      const refused = yield* replyFailure(
        () =>
          new Response('{"error":{"code":409,"message":"a reply to this chat is under way"}}', {
            status: 409,
            headers: { "content-type": "application/json" },
          }),
      );
      assert.isFalse(connectionLost(refused));

      const malformedJson = yield* Effect.gen(function* () {
        const taverne = yield* Taverne;
        return yield* taverne.health(undefined).pipe(Effect.flip);
      }).pipe(
        Effect.provide(
          answering(
            () =>
              new Response("{not json", {
                status: 200,
                headers: { "content-type": "application/json" },
              }),
          ),
        ),
      );
      assert.isFalse(connectionLost(malformedJson));
    }),
  );
});

const transportFailure = (request: HttpClientRequest.HttpClientRequest) =>
  Effect.fail(
    new HttpClientError.HttpClientError({
      reason: new HttpClientError.TransportError({ request, description: "offline" }),
    }),
  );

describe("session expiry and wake-up resilience", () => {
  it("recognises 401 and HTML proxy gates as auth failures", () => {
    assert.isTrue(isAuthFailureResponse(401, "application/json"));
    assert.isTrue(isAuthFailureResponse(401, undefined));
    assert.isTrue(isAuthFailureResponse(200, "text/html; charset=utf-8"));
    assert.isTrue(isAuthFailureResponse(200, "TEXT/HTML"));
    assert.isFalse(isAuthFailureResponse(200, "application/json"));
    assert.isFalse(isAuthFailureResponse(404, "application/json"));
    assert.isFalse(isAuthFailureResponse(500, undefined));
  });

  it.effect(
    "probeHealth flags redirects, 401, and HTML login pages but not healthy JSON or drops",
    () =>
      Effect.gen(function* () {
        const headersOf = (contentType: string | null) => ({
          get: (name: string) => (name.toLowerCase() === "content-type" ? contentType : null),
        });
        assert.isTrue(
          yield* probeHealth(
            async () => ({ type: "opaqueredirect", status: 0, headers: headersOf(null) }),
            "/api/health",
          ),
        );
        assert.isTrue(
          yield* probeHealth(
            async () => ({ type: "basic", status: 302, headers: headersOf(null) }),
            "/api/health",
          ),
        );
        assert.isTrue(
          yield* probeHealth(
            async () => ({ type: "basic", status: 401, headers: headersOf("text/plain") }),
            "/api/health",
          ),
        );
        assert.isTrue(
          yield* probeHealth(
            async () => ({
              type: "basic",
              status: 200,
              headers: headersOf("text/html; charset=utf-8"),
            }),
            "/api/health",
          ),
        );
        assert.isFalse(
          yield* probeHealth(
            async () => ({ type: "basic", status: 200, headers: headersOf("application/json") }),
            "/api/health",
          ),
        );
        assert.isFalse(
          yield* probeHealth(
            async () => Promise.reject(new TypeError("Failed to fetch")),
            "/api/health",
          ),
        );
      }),
  );

  it.effect("retries transient GET transport errors and does not retry POST", () =>
    Effect.gen(function* () {
      reportSessionExpired(false);
      let getAttempts = 0;
      const flakyGet = Taverne.layer("http://taverne.test").pipe(
        Layer.provide(
          Layer.succeed(
            HttpClient.HttpClient,
            HttpClient.make((request) => {
              getAttempts += 1;
              if (getAttempts < 3) return transportFailure(request);
              return Effect.succeed(
                HttpClientResponse.fromWeb(
                  request,
                  new Response(JSON.stringify({ status: "ok" }), {
                    status: 200,
                    headers: { "content-type": "application/json" },
                  }),
                ),
              );
            }),
          ),
        ),
      );

      const getFiber = yield* Effect.gen(function* () {
        const taverne = yield* Taverne;
        return yield* taverne.health(undefined);
      }).pipe(Effect.provide(flakyGet), Effect.forkChild);

      yield* TestClock.adjust("400 millis");
      yield* TestClock.adjust("400 millis");
      const result = yield* Fiber.join(getFiber);
      assert.strictEqual(getAttempts, 3);
      assert.deepStrictEqual(result, { status: "ok" });

      let postAttempts = 0;
      const flakyPost = Taverne.layer("http://taverne.test").pipe(
        Layer.provide(
          Layer.succeed(
            HttpClient.HttpClient,
            HttpClient.make((request) => {
              postAttempts += 1;
              return transportFailure(request);
            }),
          ),
        ),
      );

      yield* Effect.gen(function* () {
        const taverne = yield* Taverne;
        return yield* taverne.createChat("Ada", { payload: {} }).pipe(Effect.flip);
      }).pipe(Effect.provide(flakyPost));
      assert.strictEqual(postAttempts, 1);
    }),
  );

  it.effect("marks session expired on proxy 401 or HTML response and clears on healthy 200", () =>
    Effect.gen(function* () {
      reportSessionExpired(false);
      const eventsFiber = yield* authExpired.pipe(
        Stream.take(2),
        Stream.runCollect,
        Effect.forkChild,
      );
      yield* Effect.yieldNow;

      const htmlGate = answering(
        () =>
          new Response("<html><body>Sign in</body></html>", {
            status: 200,
            headers: { "content-type": "text/html; charset=utf-8" },
          }),
      );
      const failure = yield* Effect.gen(function* () {
        const taverne = yield* Taverne;
        return yield* taverne.health(undefined).pipe(Effect.flip);
      }).pipe(Effect.provide(htmlGate));
      assert.strictEqual(yield* explain(failure), SESSION_EXPIRED_MESSAGE);

      const okServer = answering(
        () =>
          new Response(JSON.stringify({ status: "ok" }), {
            status: 200,
            headers: { "content-type": "application/json" },
          }),
      );
      yield* Effect.gen(function* () {
        const taverne = yield* Taverne;
        return yield* taverne.health(undefined);
      }).pipe(Effect.provide(okServer));

      const seen = yield* Fiber.join(eventsFiber);
      assert.deepStrictEqual([...seen], [true, false]);
      reportSessionExpired(false);
    }),
  );
});
