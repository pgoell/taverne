import { Context, Effect, Layer } from "effect";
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
