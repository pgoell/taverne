import { Schema } from "effect";
import type { Keys_Shown } from "../../../api/generated.ts";
import { AppRoute } from "../../../routes.ts";

/** Query parameters OpenRouter can append when redirecting back to Settings. */
export const OAuthCallback = Schema.Struct({
  code: Schema.optional(Schema.String),
  state: Schema.optional(Schema.String),
  error: Schema.optional(Schema.String),
  errorDescription: Schema.optional(Schema.String),
});
export type OAuthCallback = typeof OAuthCallback.Type;

export type ClassifiedCallback =
  | { readonly _tag: "Exchange"; readonly code: string; readonly state: string }
  | { readonly _tag: "Error"; readonly message: string };

/** Builds the canonical settings callback URL for OpenRouter OAuth PKCE. */
export const openRouterCallbackUrl = (
  section: "connection" | "profiles",
  origin: string = window.location.origin,
): string => new URL(AppRoute.print(AppRoute.Settings({ search: { section } })), origin).toString();

/** Extracts an OpenRouter OAuth callback payload from Settings route search params. */
export const oauthCallbackOf = (search: {
  readonly code?: string | undefined;
  readonly state?: string | undefined;
  readonly error?: string | undefined;
  readonly error_description?: string | undefined;
}): OAuthCallback | null => {
  if (
    search.code === undefined &&
    search.state === undefined &&
    search.error === undefined &&
    search.error_description === undefined
  ) {
    return null;
  }
  return {
    ...(search.code === undefined ? {} : { code: search.code }),
    ...(search.state === undefined ? {} : { state: search.state }),
    ...(search.error === undefined ? {} : { error: search.error }),
    ...(search.error_description === undefined
      ? {}
      : { errorDescription: search.error_description }),
  };
};

/** Decides whether an OpenRouter callback can be exchanged or should report an error. */
export const classifyCallback = (callback: OAuthCallback): ClassifiedCallback => {
  const error = callback.error?.trim() ?? "";
  if (error !== "") {
    if (error === "access_denied") {
      return { _tag: "Error", message: "OpenRouter sign-in was cancelled." };
    }
    const detail = callback.errorDescription?.trim() || error;
    return { _tag: "Error", message: `OpenRouter sign-in failed: ${detail}` };
  }
  const code = callback.code?.trim() ?? "";
  const state = callback.state?.trim() ?? "";
  if (code !== "" && state !== "") {
    return { _tag: "Exchange", code, state };
  }
  return {
    _tag: "Error",
    message: "OpenRouter sign-in returned an incomplete callback. Try connecting again.",
  };
};

/** User-facing confirmation message after exchanging an OpenRouter OAuth code. */
export const connectedMessage = (shown: Keys_Shown): string => {
  if (shown.origin === "environment") {
    return "Connected to OpenRouter and saved the key, but OPENROUTER_API_KEY in the server's environment overrides stored keys.";
  }
  const tail = shown.hint?.replaceAll("*", "") ?? "";
  return tail === ""
    ? "Connected to OpenRouter. Your new key is saved and active."
    : `Connected to OpenRouter. Key ending ${tail} is saved and active.`;
};
