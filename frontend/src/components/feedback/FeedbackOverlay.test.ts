import { Component } from "@effect/ui";
import { Locator, Scene } from "@effect/ui/testing";
import { Effect } from "effect";
import { describe, it } from "vitest";
import { ToastProvider, ToastProviderMessage } from "../ui/Toasts.ts";
import {
  FeedbackEvents,
  FeedbackMessage,
  FeedbackOverlayNoDeps,
  FocusFeedbackInput,
  LoadFeedbackStatus,
  SaveFeedbackSettings,
  SendFeedback,
} from "./FeedbackOverlay.ts";
import { ElementPicker, type TargetSummary } from "./inspect.ts";

const targetButton: TargetSummary = {
  tag: "button",
  label: '<button> "Send"',
  selector: 'main > form > button[aria-label="Send"]',
  text: "Send",
  classes: "inline-flex bg-primary",
  rect: { x: 120, y: 240, width: 72, height: 36 },
  styles: {
    display: "inline-flex",
    fontSize: "14px",
    padding: "0px 12px",
    borderRadius: "6px",
    color: "rgb(255, 255, 255)",
    backgroundColor: "rgb(100, 120, 220)",
  },
  attributes: [{ name: "aria-label", value: "Send" }],
  ancestors: [{ tag: "form", label: "<form>", selector: "form" }],
  route: "/chat/Alice",
  viewport: { width: 1280, height: 800 },
};

const targetForm: TargetSummary = {
  ...targetButton,
  tag: "form",
  label: "<form>",
  selector: "main > form",
  rect: { x: 80, y: 220, width: 640, height: 80 },
};

describe("FeedbackOverlay", () => {
  it("enters picking mode, loads T3 sessions, picks an element, switches ancestor, and sends feedback", () => {
    Effect.gen(function* () {
      const s = yield* Scene.make(FeedbackOverlayNoDeps, {});

      s.expect(Locator.attr("data-t3-feedback-ui", "trigger")).toHaveAttribute(
        "aria-pressed",
        "false",
      );

      s.click(Locator.attr("data-t3-feedback-ui", "trigger"))
        .expectHas(LoadFeedbackStatus.make({ bridgeUrl: "", token: "" }))
        .expectMount(ElementPicker({}));

      s.resolve(
        LoadFeedbackStatus,
        FeedbackMessage.SucceededLoadStatus({
          connected: true,
          defaultThreadId: "thread-1",
          threads: [
            { threadId: "thread-1", title: "Frontend feedback", status: "idle", isCurrent: true },
          ],
          reason: "",
        }),
      );

      s.mounted(ElementPicker, {
        _tag: "Picked",
        candidates: [targetButton, targetForm],
      }).expectMount(FocusFeedbackInput({}));

      s.expect(Locator.attr("data-t3-feedback-ui", "popover")).toHaveText(/<button> "Send"/);

      s.click(Locator.text("form"));
      s.expect(Locator.attr("data-t3-feedback-ui", "popover")).toHaveText(/<form>/);

      s.fire(Locator.attr("aria-label", "Feedback for selected element"), "input", {
        value: "Add more spacing",
      });
      s.click(Locator.text("Send to session")).expectHas(
        SendFeedback.make({
          bridgeUrl: "",
          token: "",
          feedback: "Add more spacing",
          target: targetForm,
          threadId: "thread-1",
          createNewThread: false,
        }),
      );

      s.resolve(
        SendFeedback,
        FeedbackMessage.SucceededSend({ threadId: "thread-1", title: null, created: false }),
      )
        .sent(
          ToastProvider,
          ToastProviderMessage.RequestedToast({
            title: "Sent to T3 session",
            text: "Add more spacing",
            tone: "success",
          }),
        )
        .expectMount(ElementPicker({}));
    }).pipe(Effect.scoped, Effect.runSync);
  });

  it("lets remote users save bridge URL and token or hide the overlay", () => {
    Effect.gen(function* () {
      const s = yield* Scene.make(FeedbackOverlayNoDeps, { allowHide: true });
      s.click(Locator.attr("data-t3-feedback-ui", "trigger"))
        .expectHas(LoadFeedbackStatus.make({ bridgeUrl: "", token: "" }))
        .expectMount(ElementPicker({}));

      s.resolve(
        LoadFeedbackStatus,
        FeedbackMessage.FailedLoadStatus({ reason: "Bridge unreachable" }),
      );

      s.mounted(ElementPicker, { _tag: "Picked", candidates: [targetButton] }).expectMount(
        FocusFeedbackInput({}),
      );

      s.fire(Locator.attr("aria-label", "Bridge URL"), "input", {
        value: "http://127.0.0.1:4319",
      });
      s.fire(Locator.attr("aria-label", "Bridge token"), "input", {
        value: "secret-tok",
      });
      s.click(Locator.text("Save & connect"))
        .expectHas(
          SaveFeedbackSettings.make({
            enabled: true,
            bridgeUrl: "http://127.0.0.1:4319",
            token: "secret-tok",
          }),
        )
        .expectHas(
          LoadFeedbackStatus.make({
            bridgeUrl: "http://127.0.0.1:4319",
            token: "secret-tok",
          }),
        );

      s.resolve(SaveFeedbackSettings, Component.noop);
      s.resolve(
        LoadFeedbackStatus,
        FeedbackMessage.SucceededLoadStatus({
          connected: true,
          defaultThreadId: "thread-remote",
          threads: [
            { threadId: "thread-remote", title: "Live session", status: "idle", isCurrent: true },
          ],
          reason: "",
        }),
      );

      s.click(Locator.attr("aria-label", "Bridge connection settings"));
      s.click(Locator.text("Hide feedback button"))
        .expectHas(
          SaveFeedbackSettings.make({
            enabled: false,
            bridgeUrl: "http://127.0.0.1:4319",
            token: "secret-tok",
          }),
        )
        .emitted(FeedbackEvents.RequestedHide());
      s.resolve(SaveFeedbackSettings, Component.noop);
    }).pipe(Effect.scoped, Effect.runSync);
  });
});
