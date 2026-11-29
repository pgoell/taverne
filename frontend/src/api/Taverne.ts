import { Context, Effect, Layer, Predicate } from "effect";
import { HttpClient, HttpClientRequest } from "effect/http";
import { make, type TaverneApi } from "./generated.ts";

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

const characterPath = (card: string) => `/api/characters/${encodeURIComponent(card)}`;

/** The URL of a character's full picture, the PNG that holds its card. */
export const pictureUrl = (card: string): string => `${characterPath(card)}/picture`;

/** The URL of a character's 96 by 144 thumbnail. */
export const thumbnailUrl = (card: string): string => `${characterPath(card)}/thumbnail`;
