import { Command, Component } from "@effect/ui";
import { Html, HtmlSubscription } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { ToastProvider, ToastProviderMessage } from "../ui/Toasts.ts";
import { formatFeedbackPrompt, isFeedbackToggleShortcut, TargetSummary } from "./inspect.ts";
import {
  FeedbackMessage,
  FeedbackModel,
  type FeedbackThread,
  FocusFeedbackInput,
  NEW_THREAD_VALUE,
  renderFeedbackOverlay,
  selectedCandidate,
} from "./views.ts";

export { FeedbackMessage, type FeedbackThread, FocusFeedbackInput };

/** Fetches T3 Code bridge status and active sessions from the Vite dev server. */
export class LoadFeedbackStatus extends Command.Service<LoadFeedbackStatus>()(
  "feedback/LoadFeedbackStatus",
  { success: FeedbackMessage },
) {
  static readonly layer = this.toLayer(
    Effect.succeed(() =>
      Effect.tryPromise({
        try: async () => {
          const response = await fetch("/__t3_feedback/status", {
            headers: { Accept: "application/json" },
          });
          const json = (await response.json().catch(() => ({}))) as {
            readonly connected?: boolean;
            readonly defaultThreadId?: string | null;
            readonly threads?: ReadonlyArray<FeedbackThread>;
            readonly reason?: string;
            readonly error?: string;
          };
          if (!response.ok) {
            throw new Error(
              typeof json.error === "string" && json.error !== ""
                ? json.error
                : `Bridge answered ${response.status}.`,
            );
          }
          return FeedbackMessage.SucceededLoadStatus({
            connected: json.connected === true,
            defaultThreadId: json.defaultThreadId ?? null,
            threads: Array.isArray(json.threads) ? json.threads : [],
            reason: typeof json.reason === "string" ? json.reason : "",
          });
        },
        catch: (error) =>
          error instanceof Error ? error.message : "Could not reach the dev feedback bridge.",
      }).pipe(
        Effect.catch((reason) => Effect.succeed(FeedbackMessage.FailedLoadStatus({ reason }))),
      ),
    ),
  );
}

/** Sends selected element metadata and feedback text to the Vite dev T3 Code bridge. */
export class SendFeedback extends Command.Service<SendFeedback>()("feedback/SendFeedback", {
  args: {
    feedback: Schema.String,
    target: TargetSummary,
    threadId: Schema.NullOr(Schema.String),
    createNewThread: Schema.Boolean,
  },
  success: FeedbackMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.succeed(({ feedback, target, threadId, createNewThread }) =>
      Effect.tryPromise({
        try: async () => {
          const response = await fetch("/__t3_feedback", {
            method: "POST",
            headers: { "Content-Type": "application/json", Accept: "application/json" },
            body: JSON.stringify({ feedback, target, threadId, createNewThread }),
          });
          const json = (await response.json().catch(() => ({}))) as {
            readonly ok?: boolean;
            readonly threadId?: string | null;
            readonly title?: string | null;
            readonly created?: boolean;
            readonly error?: string;
          };
          if (!response.ok || json.ok !== true) {
            throw new Error(
              typeof json.error === "string" && json.error !== ""
                ? json.error
                : `Bridge answered ${response.status}.`,
            );
          }
          return FeedbackMessage.SucceededSend({
            threadId: json.threadId ?? threadId,
            title: json.title ?? null,
            created: json.created === true,
          });
        },
        catch: (error) => (error instanceof Error ? error.message : "Failed to send feedback."),
      }).pipe(Effect.catch((error) => Effect.succeed(FeedbackMessage.FailedSend({ error })))),
    ),
  );
}

/** Copies the formatted feedback prompt to the clipboard as an offline fallback. */
export class CopyFeedbackPrompt extends Command.Service<CopyFeedbackPrompt>()(
  "feedback/CopyFeedbackPrompt",
  { args: { prompt: Schema.String }, success: FeedbackMessage },
) {
  static readonly layer = this.toLayer(
    Effect.succeed(({ prompt }) =>
      Effect.tryPromise({
        try: async () => {
          await navigator.clipboard.writeText(prompt);
          return FeedbackMessage.CompletedCopy();
        },
        catch: () => "Clipboard access failed.",
      }).pipe(Effect.catch((error) => Effect.succeed(FeedbackMessage.FailedSend({ error })))),
    ),
  );
}

const FeedbackOverlayDef = Html.component({
  name: "FeedbackOverlay",
  model: FeedbackModel,
  message: FeedbackMessage,
  restore: false,
});

const resolvedSelection = (
  current: string,
  defaultThreadId: string | null,
  threads: ReadonlyArray<FeedbackThread>,
): string => {
  if (current === NEW_THREAD_VALUE) return current;
  if (current !== "" && threads.some((thread) => thread.threadId === current)) return current;
  if (defaultThreadId !== null && defaultThreadId !== "") return defaultThreadId;
  return threads[0]?.threadId ?? NEW_THREAD_VALUE;
};

const keyShortcut = (
  mode: FeedbackModel["mode"],
  input: {
    readonly key: string;
    readonly code: string;
    readonly alt: boolean;
    readonly shift: boolean;
    readonly ctrl: boolean;
    readonly meta: boolean;
    readonly editable: boolean;
    readonly defaultPrevented: boolean;
  },
): FeedbackMessage | undefined => {
  if (input.defaultPrevented) return undefined;
  if (isFeedbackToggleShortcut(input)) return FeedbackMessage.PressedToggleShortcut();
  if (mode === "off") return undefined;
  if (input.key === "Escape") return FeedbackMessage.PressedEscape();
  if (mode === "composing" && !input.editable && input.key === "ArrowUp") {
    return FeedbackMessage.PressedStepAncestor({ delta: 1 });
  }
  if (mode === "composing" && !input.editable && input.key === "ArrowDown") {
    return FeedbackMessage.PressedStepAncestor({ delta: -1 });
  }
  return undefined;
};

const clampIndex = (index: number, count: number): number =>
  count <= 0 ? 0 : Math.min(count - 1, Math.max(0, index));

const toggleMode = FeedbackOverlayDef.update("ClickedToggle", ($) =>
  $.model.mode === "off"
    ? $.evolve({
        mode: "picking",
        hovered: null,
        candidates: [],
        selectedIndex: 0,
        error: null,
        copied: false,
        loadingStatus: true,
      }).run(LoadFeedbackStatus.make({}))
    : $.evolve({ mode: "off", hovered: null, candidates: [], error: null }),
);

/**
 * Dev-only click-to-feedback overlay: highlights hovered UI elements, captures
 * DOM and route context on click, and sends feedback to a local T3 Code session.
 */
export const FeedbackOverlayNoDeps = FeedbackOverlayDef.make({
  init: () => ({
    mode: "off",
    hovered: null,
    candidates: [],
    selectedIndex: 0,
    draft: "",
    selectedThread: "",
    bridge: null,
    loadingStatus: false,
    sending: false,
    copied: false,
    error: null,
  }),
  update: {
    ClickedToggle: toggleMode,
    PressedToggleShortcut: ($) => toggleMode($, FeedbackMessage.ClickedToggle()),
    PressedEscape: ($) =>
      $.model.mode === "composing"
        ? $.evolve({
            mode: "picking",
            candidates: [],
            selectedIndex: 0,
            error: null,
            copied: false,
          })
        : $.evolve({ mode: "off", hovered: null, candidates: [], error: null }),
    PressedStepAncestor: ($, { delta }) =>
      $.evolve({
        selectedIndex: clampIndex($.model.selectedIndex + delta, $.model.candidates.length),
      }),
    HoveredElement: ($, { label, rect }) =>
      $.model.mode === "picking" ? $.evolve({ hovered: { label, rect } }) : $.model,
    ClearedHover: ($) => ($.model.hovered === null ? $.model : $.evolve({ hovered: null })),
    PickedElement: ($, { candidates }) =>
      $.evolve({
        mode: "composing",
        hovered: null,
        candidates,
        selectedIndex: 0,
        error: null,
        copied: false,
      }),
    SelectedAncestor: ($, { index }) =>
      $.evolve({ selectedIndex: clampIndex(index, $.model.candidates.length), copied: false }),
    UpdatedDraft: ($, { value }) => $.evolve({ draft: value, error: null, copied: false }),
    SelectedThread: ($, { value }) => $.evolve({ selectedThread: value, error: null }),
    ClickedRefreshStatus: ($) =>
      $.evolve({ loadingStatus: true, error: null }).run(LoadFeedbackStatus.make({})),
    ClickedPickAgain: ($) =>
      $.evolve({ mode: "picking", hovered: null, candidates: [], error: null, copied: false }),
    ClickedClose: ($) =>
      $.evolve({ mode: "off", hovered: null, candidates: [], error: null, copied: false }),
    RequestedSend: ($) => {
      const target = selectedCandidate($.model);
      const feedback = $.model.draft.trim();
      if (target === undefined || feedback === "" || $.model.sending) return $.model;
      if ($.model.bridge?.connected !== true) {
        return $.evolve({ error: "T3 Code session is not connected." });
      }
      const createNewThread = $.model.selectedThread === NEW_THREAD_VALUE;
      const threadId = createNewThread
        ? null
        : $.model.selectedThread !== ""
          ? $.model.selectedThread
          : $.model.bridge.defaultThreadId;
      return $.evolve({ sending: true, error: null }).run(
        SendFeedback.make({ feedback, target, threadId, createNewThread }),
      );
    },
    ClickedCopy: ($) => {
      const target = selectedCandidate($.model);
      const feedback = $.model.draft.trim();
      if (target === undefined || feedback === "") return $.model;
      return $.run(CopyFeedbackPrompt.make({ prompt: formatFeedbackPrompt(feedback, target) }));
    },
    CompletedCopy: ($) =>
      $.evolve({ copied: true }).send(
        ToastProvider,
        ToastProviderMessage.RequestedToast({
          title: "Feedback prompt copied",
          text: "Paste it into any T3 Code session.",
          tone: "info",
        }),
      ),
    SucceededLoadStatus: ($, { connected, defaultThreadId, threads, reason }) =>
      $.evolve({
        loadingStatus: false,
        bridge: { connected, defaultThreadId, threads, reason },
        selectedThread: resolvedSelection($.model.selectedThread, defaultThreadId, threads),
      }),
    FailedLoadStatus: ($, { reason }) =>
      $.evolve({
        loadingStatus: false,
        bridge: { connected: false, defaultThreadId: null, threads: [], reason },
      }),
    SucceededSend: ($, { threadId, title, created }) => {
      const summary = $.model.draft.trim();
      const preview = summary.length <= 72 ? summary : `${summary.slice(0, 71)}…`;
      const nextThread = threadId ?? $.model.selectedThread;
      const nextBridge =
        created && threadId !== null && $.model.bridge !== null
          ? {
              ...$.model.bridge,
              threads: [
                { threadId, title: title ?? "UI feedback", status: "running", isCurrent: false },
                ...$.model.bridge.threads,
              ],
            }
          : $.model.bridge;
      return $.evolve({
        mode: "picking",
        sending: false,
        draft: "",
        candidates: [],
        selectedIndex: 0,
        hovered: null,
        error: null,
        copied: false,
        selectedThread: nextThread,
        bridge: nextBridge,
      }).send(
        ToastProvider,
        ToastProviderMessage.RequestedToast({
          title: created ? "Started T3 session" : "Sent to T3 session",
          text: preview,
          tone: "success",
        }),
      );
    },
    FailedSend: ($, { error }) => $.evolve({ sending: false, error }),
  },
  subscriptions: ({ model }) => [
    HtmlSubscription.onDocument("keydown", (event) => keyShortcut(model.mode, event)),
  ],
  view: renderFeedbackOverlay,
});

export const FeedbackOverlay = FeedbackOverlayNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(LoadFeedbackStatus.layer, SendFeedback.layer, CopyFeedbackPrompt.layer),
  ),
);
