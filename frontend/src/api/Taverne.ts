import { Context, Effect, Layer, Predicate, Schema } from "effect";
import { HttpClient, HttpClientError, HttpClientRequest } from "effect/http";
import { Failure, make, type TaverneApi } from "./generated.ts";

/**
 * taverne's HTTP API, one function per operation of `openapi.json`. The reply
 * is `replySse`, a stream of the events `Reply_Streamed` describes.
 */
export class Taverne extends Context.Service<Taverne, TaverneApi>()("taverne/api/Taverne") {
  /** The API at `origin`, or at the page's own origin when it is left out. */
  static readonly layer = (origin?: string) =>
    Layer.effect(
      Taverne,
      Effect.map(HttpClient.HttpClient, (http) =>
        make(
          origin === undefined
            ? http
            : http.pipe(HttpClient.mapRequest(HttpClientRequest.prependUrl(origin))),
        ),
      ),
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

/** An API call whose failure is the reason a person can read. */
export const withReason = <A, E, R>(call: Effect.Effect<A, E, R>): Effect.Effect<A, string, R> =>
  call.pipe(Effect.catch((failure) => Effect.flatMap(explain(failure), Effect.fail)));

const characterPath = (card: string) => `/api/characters/${encodeURIComponent(card)}`;

/** The URL of a character's full picture, the PNG that holds its card. */
export const pictureUrl = (card: string): string => `${characterPath(card)}/picture`;

/** The URL of a character's 96 by 144 thumbnail. */
export const thumbnailUrl = (card: string): string => `${characterPath(card)}/thumbnail`;
