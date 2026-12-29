import { Context, Effect, Layer, Predicate, Schema } from "effect";
import { HttpClient, HttpClientError, HttpClientRequest } from "effect/http";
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
  /** The API at `origin`, or at the page's own origin when it is left out. */
  static readonly layer = (origin?: string) =>
    Layer.effect(
      Taverne,
      Effect.map(HttpClient.HttpClient, (client) => {
        const http =
          origin === undefined
            ? client
            : client.pipe(HttpClient.mapRequest(HttpClientRequest.prependUrl(origin)));
        return { ...make(http), upload: uploads(http) };
      }),
    );
}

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
  if (response === undefined) return Effect.succeed(reasonOf(failure));
  return response.json.pipe(
    Effect.flatMap(Schema.decodeUnknownEffect(Failure)),
    Effect.map(({ error }) => error.message),
    Effect.orElseSucceed(() => reasonOf(failure)),
  );
};

/**
 * Whether a call failed because its connection went, not because the server
 * refused it: a phone that leaves the browser for another app drops it. The
 * server finishes a reply it took on whether or not anyone still reads it.
 */
export const connectionLost = (failure: unknown): boolean =>
  failure instanceof HttpClientError.HttpClientError &&
  (failure.reason._tag === "TransportError" || failure.reason._tag === "DecodeError");

/** An API call whose failure is the reason a person can read. */
export const withReason = <A, E, R>(call: Effect.Effect<A, E, R>): Effect.Effect<A, string, R> =>
  call.pipe(Effect.catch((failure) => Effect.flatMap(explain(failure), Effect.fail)));

const characterPath = (card: string) => `/api/characters/${encodeURIComponent(card)}`;

const versioned = (path: string, version?: number): string =>
  version === undefined ? path : `${path}?v=${version}`;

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
