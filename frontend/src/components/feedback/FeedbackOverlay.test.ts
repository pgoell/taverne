import { Locator, Scene } from "@effect/ui/testing";
import { Effect } from "effect";
import { describe, it } from "vitest";
import { ToastProvider, ToastProviderMessage } from "../ui/Toasts.ts";
import {
  FeedbackMessage,
  FeedbackOverlayNoDeps,
  FocusFeedbackInput,
  LoadFeedbackStatus,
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
        .expectHas(LoadFeedbackStatus.make({}))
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

  it("shows the bridge error inline when sending fails", () => {
    Effect.gen(function* () {
      const s = yield* Scene.make(FeedbackOverlayNoDeps, {});
      s.click(Locator.attr("data-t3-feedback-ui", "trigger"))
        .expectHas(LoadFeedbackStatus.make({}))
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

      s.mounted(ElementPicker, { _tag: "Picked", candidates: [targetButton] }).expectMount(
        FocusFeedbackInput({}),
      );
      s.fire(Locator.attr("aria-label", "Feedback for selected element"), "input", {
        value: "Make it bigger",
      });
      s.click(Locator.text("Send to session")).expectHas(
        SendFeedback.make({
          feedback: "Make it bigger",
          target: targetButton,
          threadId: "thread-1",
          createNewThread: false,
        }),
      );

      s.resolve(SendFeedback, FeedbackMessage.FailedSend({ error: "Session unavailable" }));
      s.expect(Locator.attr("role", "alert")).toHaveText("Session unavailable");
    }).pipe(Effect.scoped, Effect.runSync);
  });
});
