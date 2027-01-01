import { Context, Effect, Layer, Predicate, Queue, Schedule, Schema, Stream } from "effect";
import {
  HttpClient,
  HttpClientError,
  HttpClientRequest,
  type HttpClientResponse,
} from "effect/http";
import { Failure, make, type ReplacePictureParams, type TaverneApi } from "./generated.ts";

/** A file to send as a request's body: its bytes and its media type. */
export interface Upload {
  readonly bytes: Uint8Array;
  readonly type: string;
}

/**
 * The media types a browser sends to another site without asking it first
 * (<https://fetch.spec.whatwg.org/#cors-safelisted-request-header>), which
 * the server refuses on a write. An upload of one goes as octet-stream.
 */
const unasked = ["", "text/plain", "application/x-www-form-urlencoded", "multipart/form-data"];

const sentAs = (type: string) =>
  unasked.includes(type.split(";")[0]?.trim().toLowerCase() ?? "")
    ? "application/octet-stream"
    : type;

/** An upload of a browser `File` or `Blob`, as its own media type. */
export const uploadOf = (file: Blob): Effect.Effect<Upload> =>
  Effect.map(
    Effect.promise(() => file.arrayBuffer()),
    (buffer) => ({ bytes: new Uint8Array(buffer), type: file.type }),
  );

/** The part of a picture to keep, in the picture's own pixels. */
export type Crop = ReplacePictureParams;

/** Message shown when a reverse proxy rejects an API call because login expired. */
export const SESSION_EXPIRED_MESSAGE = "Your session expired. Sign in again to reconnect.";

const sessionListeners = new Set<(expired: boolean) => void>();
let lastSessionExpired = false;

/** Broadcasts whether the reverse-proxy auth session appears expired. */
export const reportSessionExpired = (expired: boolean): void => {
  if (lastSessionExpired === expired) return;
  lastSessionExpired = expired;
  for (const listener of sessionListeners) listener(expired);
};

/** Stream of session-expiry state changes observed by API requests. */
export const authExpired: Stream.Stream<boolean> = Stream.callback<boolean>((queue) =>
  Effect.acquireRelease(
    Effect.sync(() => {
      const listener = (expired: boolean) => {
        Queue.offerUnsafe(queue, expired);
      };
      sessionListeners.add(listener);
      if (lastSessionExpired) Queue.offerUnsafe(queue, true);
      return listener;
    }),
    (listener) =>
      Effect.sync(() => {
        sessionListeners.delete(listener);
      }),
  ),
);

const isHtmlType = (contentType: string | null | undefined): boolean =>
  typeof contentType === "string" && contentType.toLowerCase().includes("text/html");

/**
 * Whether an `/api/...` response came from a reverse-proxy login gate rather
 * than taverne itself: taverne never answers 401 and never serves `text/html`
 * under `/api`.
 */
export const isAuthFailureResponse = (
  status: number,
  contentType: string | null | undefined,
): boolean => status === 401 || isHtmlType(contentType);

/** Shape of a `fetch` response inspected by [`probeHealth`]. */
export interface HealthProbeResponse {
  readonly type: string;
  readonly status: number;
  readonly headers: { readonly get: (name: string) => string | null };
}

/**
 * Probes `/api/health` with `redirect: "manual"` to tell a reverse-proxy login
 * redirect (such as oauth2-proxy redirecting to an external IdP, which `fetch`
 * reports as a CORS `TransportError`) apart from a transient network drop.
 */
export const probeHealth = (
  fetcher: (input: string, init: RequestInit) => Promise<HealthProbeResponse>,
  url: string,
): Effect.Effect<boolean> =>
  Effect.tryPromise(() =>
    fetcher(url, { redirect: "manual", cache: "no-store", credentials: "same-origin" }),
  ).pipe(
    Effect.map(
      (res) =>
        res.type === "opaqueredirect" ||
        (res.status >= 300 && res.status < 400) ||
        isAuthFailureResponse(res.status, res.headers.get("content-type")),
    ),
    Effect.orElseSucceed(() => false),
  );

const probeBrowserSession = (origin?: string): Effect.Effect<boolean> =>
  typeof globalThis.window === "undefined" || typeof globalThis.fetch !== "function"
    ? Effect.succeed(false)
    : probeHealth(globalThis.fetch.bind(globalThis), `${origin ?? ""}/api/health`);

const isRetryableRead = (request: HttpClientRequest.HttpClientRequest): boolean =>
  (request.method === "GET" || request.method === "HEAD") &&
  !request.url.endsWith("/api/events") &&
  !request.url.includes("/api/events?");

const isTransportError = (failure: unknown): boolean =>
  failure instanceof HttpClientError.HttpClientError && failure.reason._tag === "TransportError";

const checkResponseAuth = (
  response: HttpClientResponse.HttpClientResponse,
): Effect.Effect<HttpClientResponse.HttpClientResponse, HttpClientError.HttpClientError> => {
  const contentType = response.headers["content-type"];
  if (isAuthFailureResponse(response.status, contentType)) {
    reportSessionExpired(true);
    return Effect.fail(
      new HttpClientError.HttpClientError({
        reason: new HttpClientError.StatusCodeError({
          request: response.request,
          response,
          description: SESSION_EXPIRED_MESSAGE,
        }),
      }),
    );
  }
  if (response.status >= 200 && response.status < 300) reportSessionExpired(false);
  return Effect.succeed(response);
};

const withResilience = (client: HttpClient.HttpClient, origin?: string): HttpClient.HttpClient =>
  client.pipe(
    HttpClient.transform((effect, request) => {
      const guarded = effect.pipe(
        Effect.flatMap(checkResponseAuth),
        Effect.tapError((failure) =>
          isTransportError(failure)
            ? probeBrowserSession(origin).pipe(
                Effect.tap((expired) =>
                  expired ? Effect.sync(() => reportSessionExpired(true)) : Effect.void,
                ),
              )
            : Effect.void,
        ),
      );
      if (!isRetryableRead(request)) return guarded;
      return guarded.pipe(
        Effect.retry({
          times: 2,
          schedule: Schedule.spaced("400 millis"),
          while: (failure) => isTransportError(failure) && !lastSessionExpired,
        }),
      );
    }),
  );

/**
 * The operations whose body is a file. The generator gives them no body
 * argument, so each sends `upload` as it is, with the upload's media type,
 * which the server's cross-site guard asks for: `text/plain` and the other
 * types it refuses, and none at all, go as `application/octet-stream`. Each
 * answers what the generated operation answers.
 */
export interface Uploads {
  /** A PNG, JSON, CharX or BYAF card file. */
  readonly importCharacter: (upload: Upload) => ReturnType<TaverneApi["importCharacter"]>;
  /** A chat file: `application/jsonl` for SillyTavern's, `application/json` for the others. */
  readonly importChat: (card: string, upload: Upload) => ReturnType<TaverneApi["importChat"]>;
  readonly replacePicture: (
    card: string,
    upload: Upload,
    crop?: Crop,
  ) => ReturnType<TaverneApi["replacePicture"]>;
  readonly replacePersonaPicture: (
    avatar: string,
    upload: Upload,
    crop?: Crop,
  ) => ReturnType<TaverneApi["replacePersonaPicture"]>;
  readonly uploadBackground: (
    name: string,
    upload: Upload,
  ) => ReturnType<TaverneApi["uploadBackground"]>;
  /** A picture to show beside the chat as the character's `sprite` expression. */
  readonly uploadSprite: (
    card: string,
    sprite: string,
    upload: Upload,
  ) => ReturnType<TaverneApi["uploadSprite"]>;
  /** A zip of pictures, each named after the expression it is shown for. */
  readonly uploadSpritePack: (
    card: string,
    upload: Upload,
  ) => ReturnType<TaverneApi["uploadSpritePack"]>;
  /** A text file for a message, kept under `name` to show. */
  readonly addFile: (name: string, upload: Upload) => ReturnType<TaverneApi["addFile"]>;
  /** A picture, video or sound for the messages of the character `folder` names. */
  readonly addMedia: (folder: string, upload: Upload) => ReturnType<TaverneApi["addMedia"]>;
  /** A SillyTavern `.zip` workspace backup to restore into `default-user/`. */
  readonly importWorkspace: (upload: Upload) => ReturnType<TaverneApi["importWorkspace"]>;
}

const uploads = (http: HttpClient.HttpClient): Uploads => {
  const sending = (
    upload: Upload,
    change: (
      request: HttpClientRequest.HttpClientRequest,
    ) => HttpClientRequest.HttpClientRequest = (request) => request,
  ) =>
    make(
      http.pipe(
        HttpClient.mapRequest((request) =>
          change(HttpClientRequest.bodyUint8Array(request, upload.bytes, sentAs(upload.type))),
        ),
      ),
    );
  return {
    importCharacter: (upload) => sending(upload).importCharacter(undefined),
    importChat: (card, upload) => sending(upload).importChat(card, { payload: "" }),
    replacePicture: (card, upload, crop) => sending(upload).replacePicture(card, { params: crop }),
    replacePersonaPicture: (avatar, upload, crop) =>
      sending(upload).replacePersonaPicture(avatar, { params: crop }),
    uploadBackground: (name, upload) => sending(upload).uploadBackground(name, undefined),
    uploadSprite: (card, sprite, upload) => sending(upload).uploadSprite(card, sprite, undefined),
    uploadSpritePack: (card, upload) => sending(upload).uploadSpritePack(card, undefined),
    addFile: (name, upload) =>
      sending(upload, HttpClientRequest.setUrlParam("name", name)).addFile(undefined),
    addMedia: (folder, upload) => sending(upload).addMedia(folder, undefined),
    importWorkspace: (upload) =>
      sending({ bytes: upload.bytes, type: "application/zip" }).importWorkspace(undefined),
  };
};

/**
 * taverne's HTTP API, one function per operation of `openapi.json`, and
 * `upload` for the operations whose body is a file. The reply is `replySse`,
 * a stream of the events `Reply_Streamed` describes.
 */
export class Taverne extends Context.Service<Taverne, TaverneApi & { readonly upload: Uploads }>()(
  "taverne/api/Taverne",
) {
  /**
   * The API at `origin`, or at the page's own origin when it is left out. The
   * page's own is one layer, so every component that provides it shares one
   * build in a runtime's `Layer.MemoMap`.
   */
  static readonly layer = (origin?: string) => (origin === undefined ? pageOrigin : apiAt(origin));
}

const apiAt = (origin: string | undefined) =>
  Layer.effect(
    Taverne,
    Effect.map(HttpClient.HttpClient, (client) => {
      const prefixed =
        origin === undefined
          ? client
          : client.pipe(HttpClient.mapRequest(HttpClientRequest.prependUrl(origin)));
      const http = withResilience(prefixed, origin);
      return { ...make(http), upload: uploads(http) };
    }),
  );

const pageOrigin = apiAt(undefined);

/** What a failed call says: the server's `Failure` message when it sent one. */
export const reasonOf = (failure: unknown): string => {
  const cause: unknown = Predicate.hasProperty(failure, "cause") ? failure.cause : undefined;
  const error: unknown = Predicate.hasProperty(cause, "error") ? cause.error : undefined;
  if (Predicate.hasProperty(error, "message") && Predicate.isString(error.message)) {
    return error.message;
  }
  return String(failure);
};

/**
 * What a failed call says, reading the server's `Failure` body from an
 * answer that is not 2xx, which the generated client leaves unread.
 */
export const explain = (failure: unknown): Effect.Effect<string> => {
  const response =
    failure instanceof HttpClientError.HttpClientError ? failure.response : undefined;
  if (response === undefined) {
    return Effect.succeed(lastSessionExpired ? SESSION_EXPIRED_MESSAGE : reasonOf(failure));
  }
  if (isAuthFailureResponse(response.status, response.headers["content-type"])) {
    return Effect.succeed(SESSION_EXPIRED_MESSAGE);
  }
  return response.json.pipe(
    Effect.flatMap(Schema.decodeUnknownEffect(Failure)),
    Effect.map(({ error }) => error.message),
    Effect.orElseSucceed(() => reasonOf(failure)),
  );
};

const isEventStream = (contentType: string | undefined): boolean =>
  contentType?.toLowerCase().includes("text/event-stream") === true;

const isStreamAbort = (cause: unknown): boolean =>
  cause instanceof TypeError ||
  (typeof DOMException !== "undefined" && cause instanceof DOMException);

/**
 * Whether a call failed because its connection went, not because the server
 * refused it or sent a response that could not be decoded: a phone that leaves
 * the browser for another app drops the stream. The server finishes a reply it
 * took on whether or not anyone still reads it.
 */
export const connectionLost = (failure: unknown): boolean => {
  if (!(failure instanceof HttpClientError.HttpClientError)) return false;
  if (failure.reason._tag === "TransportError") return true;
  return (
    failure.reason._tag === "DecodeError" &&
    isEventStream(failure.response?.headers["content-type"]) &&
    isStreamAbort(failure.reason.cause)
  );
};

/** An API call whose failure is the reason a person can read. */
export const withReason = <A, E, R>(call: Effect.Effect<A, E, R>): Effect.Effect<A, string, R> =>
  call.pipe(Effect.catch((failure) => Effect.flatMap(explain(failure), Effect.fail)));

const characterPath = (card: string) => `/api/characters/${encodeURIComponent(card)}`;

const versioned = (path: string, version?: number): string =>
  version === undefined ? path : `${path}?v=${version}-t2`;

/**
 * The URL of a character's 512 by 768 portrait, the picture to show large.
 * Give `version`, such as the list's `modified`, and the browser keeps the
 * portrait without asking again until the version changes.
 */
export const portraitUrl = (card: string, version?: number): string =>
  versioned(`${characterPath(card)}/portrait`, version);

/** The URL of a character's full-resolution original PNG card image. */
export const pictureUrl = (card: string, version?: number): string =>
  versioned(`${characterPath(card)}/picture`, version);

/** The URL of a character's 96 by 144 thumbnail. */
export const thumbnailUrl = (card: string, version?: number): string =>
  versioned(`${characterPath(card)}/thumbnail`, version);

/** The URL of a persona's thumbnail, the picture file `avatar` names. */
export const personaThumbnailUrl = (avatar: string, version?: number): string =>
  versioned(`/api/personas/${encodeURIComponent(avatar)}/thumbnail`, version);

/** The URL of a persona's full-size picture, the file `avatar` names. */
export const personaPictureUrl = (avatar: string, version?: number): string =>
  versioned(`/api/personas/${encodeURIComponent(avatar)}/picture`, version);

/** The URL that downloads the full SillyTavern workspace backup `.zip`. */
export const workspaceExportUrl = (): string => "/api/workspace/export";
