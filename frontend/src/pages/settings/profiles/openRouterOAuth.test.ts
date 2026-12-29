/** @vitest-environment jsdom */
import { Router } from "@effect/ui";
import { HtmlScene } from "@effect/ui/html/testing";
import { Locator } from "@effect/ui/testing";
import { Effect } from "effect";
import { describe, expect, it } from "vitest";
import { AppRoute } from "../../../routes.ts";
import { FinishOpenRouterOAuth, SettingsMessage, SettingsPageNoDeps } from "../SettingsPage.ts";
import { ConnectionMessage, ConnectionNoDeps, StartOpenRouterOAuth } from "./Connection.ts";
import { ConnectOpenRouter, KeysMessage, KeysNoDeps } from "./Keys.ts";
import {
  classifyCallback,
  connectedMessage,
  oauthCallbackOf,
  openRouterCallbackUrl,
} from "./openRouterOAuth.ts";

describe("openRouterOAuth helpers", () => {
  it("builds canonical settings callback URLs for localhost, Vite dev, and reverse proxies", () => {
    expect(openRouterCallbackUrl("connection", "http://localhost:5173")).toBe(
      "http://localhost:5173/settings?section=connection",
    );
    expect(openRouterCallbackUrl("profiles", "https://taverne.example")).toBe(
      "https://taverne.example/settings?section=profiles",
    );
  });

  it("extracts OAuth callback search params only when present", () => {
    expect(oauthCallbackOf({})).toBeNull();
    expect(oauthCallbackOf({ code: "c1", state: "s1" })).toEqual({ code: "c1", state: "s1" });
    expect(
      oauthCallbackOf({ error: "access_denied", error_description: "User cancelled" }),
    ).toEqual({ error: "access_denied", errorDescription: "User cancelled" });
  });

  it("classifies valid, cancelled, failed, and incomplete callbacks", () => {
    expect(classifyCallback({ code: " abc ", state: " xyz " })).toEqual({
      _tag: "Exchange",
      code: "abc",
      state: "xyz",
    });
    expect(classifyCallback({ error: "access_denied" })).toEqual({
      _tag: "Error",
      message: "OpenRouter sign-in was cancelled.",
    });
    expect(
      classifyCallback({ error: "server_error", errorDescription: "Upstream unavailable" }),
    ).toEqual({
      _tag: "Error",
      message: "OpenRouter sign-in failed: Upstream unavailable",
    });
    expect(classifyCallback({ code: "only-code" })).toEqual({
      _tag: "Error",
      message: "OpenRouter sign-in returned an incomplete callback. Try connecting again.",
    });
  });

  it("reports stored key hint or environment override clearly", () => {
    expect(connectedMessage({ origin: "stored", hint: "*******987", keys: [] })).toBe(
      "Connected to OpenRouter. Key ending 987 is saved and active.",
    );
    expect(connectedMessage({ origin: "environment", hint: "*******env", keys: [] })).toContain(
      "OPENROUTER_API_KEY",
    );
  });
});

describe("SettingsPage OpenRouter OAuth callback", () => {
  it("clears callback query params, exchanges the code, and shows dismissible feedback", () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(SettingsPageNoDeps, {
        section: "connection",
        oauth: { code: "auth-code-1", state: "state-1" },
      });

      s.expectHas(
        Router.Replace.make({
          route: AppRoute.Settings({ search: { section: "connection" } }),
        }),
      ).resolve(Router.Replace, "navigated");

      s.expectHas(FinishOpenRouterOAuth.make({ code: "auth-code-1", state: "state-1" }))
        .expect(Locator.attr("role", "status"))
        .toHaveText(/Finishing OpenRouter sign-in/);

      s.resolve(
        FinishOpenRouterOAuth,
        SettingsMessage.SucceededOAuth({
          message: "Connected to OpenRouter. Key ending 987 is saved and active.",
        }),
      )
        .expect(Locator.attr("role", "status"))
        .toHaveText(/Key ending 987/);

      s.click(Locator.attr("aria-label", "Dismiss notice"))
        .expect(Locator.attr("role", "status"))
        .toBeAbsent();
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("clears query params and reports cancellation without calling exchange", () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(SettingsPageNoDeps, {
        section: "profiles",
        oauth: { error: "access_denied" },
      });

      s.expectHas(
        Router.Replace.make({
          route: AppRoute.Settings({ search: { section: "profiles" } }),
        }),
      )
        .resolve(Router.Replace, "navigated")
        .expectNone()
        .expect(Locator.attr("role", "alert"))
        .toHaveText("OpenRouter sign-in was cancelled.");
    }).pipe(Effect.scoped, Effect.runSync);
  });
});

describe("Connection and Keys OpenRouter OAuth trigger", () => {
  it("starts OpenRouter OAuth from Connection and navigates to authorize_url", () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(ConnectionNoDeps, {});
      s.loaded("connection", {
        provider: "openrouter",
        model: null,
        url: null,
        providers: [
          { id: "openrouter", name: "OpenRouter" },
          { id: "claude", name: "Claude" },
        ],
      })
        .loaded("text", {
          selected: false,
          kind: "ooba",
          url: "",
          model: "",
          kinds: [],
          instruct_on: false,
          sysprompt_on: false,
          instruct: { name: "", names: [] },
          context: { name: "", names: [] },
          sysprompt: { name: "", names: [] },
          preset: { name: "", names: [] },
        })
        .loaded("keys", [{ provider: "openrouter", origin: null, hint: null, keys: [] }])
        .loaded("models", []);

      s.click(Locator.text("Connect with OpenRouter"))
        .expectHas(StartOpenRouterOAuth.make({}))
        .resolve(
          StartOpenRouterOAuth,
          ConnectionMessage.SucceededStartOAuth({
            url: "https://openrouter.ai/auth?callback_url=http%3A%2F%2Flocalhost%3A5173%2Fsettings%3Fsection%3Dconnection",
          }),
        )
        .expectHas(
          Router.Load.make({
            href: "https://openrouter.ai/auth?callback_url=http%3A%2F%2Flocalhost%3A5173%2Fsettings%3Fsection%3Dconnection",
          }),
        )
        .resolve(Router.Load, "navigated");
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("starts OpenRouter OAuth from Keys with the typed label", () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(KeysNoDeps, {});
      s.loaded("keys", [{ provider: "openrouter", origin: null, hint: null, keys: [] }]);

      s.type(Locator.attr("aria-label", "Label"), "Work")
        .click(Locator.text("Connect with OpenRouter"))
        .expectHas(ConnectOpenRouter.make({ label: "Work" }))
        .resolve(
          ConnectOpenRouter,
          KeysMessage.SucceededStartOAuth({
            url: "https://openrouter.ai/auth?state=abc",
          }),
        )
        .expectHas(Router.Load.make({ href: "https://openrouter.ai/auth?state=abc" }))
        .resolve(Router.Load, "navigated");
    }).pipe(Effect.scoped, Effect.runSync);
  });
});
