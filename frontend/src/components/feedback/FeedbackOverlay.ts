import { Command, Component, UiSchema } from "@effect/ui";
import { Html, HtmlSubscription } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { ToastProvider, ToastProviderMessage } from "../ui/Toasts.ts";
import {
  bridgeEndpoint,
  formatFeedbackPrompt,
  loadFeedbackSettings,
  saveFeedbackSettings,
  TargetSummary,
} from "./inspect.ts";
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

/** Events emitted by [`FeedbackOverlayNoDeps`] to its parent container. */
export const FeedbackEvents = UiSchema.TaggedEnum({
  RequestedHide: {},
});

/** Fetches T3 Code bridge status and active sessions from the configured bridge. */
export class LoadFeedbackStatus extends Command.Service<LoadFeedbackStatus>()(
  "feedback/LoadFeedbackStatus",
  {
    args: { bridgeUrl: Schema.String, token: Schema.String },
    success: FeedbackMessage,
  },
) {
  static readonly layer = this.toLayer(
    Effect.succeed(({ bridgeUrl, token }) =>
      Effect.tryPromise({
        try: async () => {
          const { url, headers } = bridgeEndpoint(bridgeUrl, token, "/__t3_feedback/status");
          const response = await fetch(url, { headers });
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
          error instanceof Error ? error.message : "Could not reach the feedback bridge.",
      }).pipe(
        Effect.catch((reason) => Effect.succeed(FeedbackMessage.FailedLoadStatus({ reason }))),
      ),
    ),
  );
}

/** Sends selected element metadata and feedback text to the configured T3 Code bridge. */
export class SendFeedback extends Command.Service<SendFeedback>()("feedback/SendFeedback", {
  args: {
    bridgeUrl: Schema.String,
    token: Schema.String,
    feedback: Schema.String,
    target: TargetSummary,
    threadId: Schema.NullOr(Schema.String),
    createNewThread: Schema.Boolean,
  },
  success: FeedbackMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.succeed(({ bridgeUrl, token, feedback, target, threadId, createNewThread }) =>
      Effect.tryPromise({
        try: async () => {
          const { url, headers } = bridgeEndpoint(bridgeUrl, token, "/__t3_feedback");
          const response = await fetch(url, {
            method: "POST",
            headers: { ...headers, "Content-Type": "application/json" },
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

/** Persists bridge URL, token, and visibility preference to browser storage. */
export class SaveFeedbackSettings extends Command.Service<SaveFeedbackSettings>()(
  "feedback/SaveFeedbackSettings",
  {
    args: { enabled: Schema.Boolean, bridgeUrl: Schema.String, token: Schema.String },
  },
) {
  static readonly layer = this.toLayer(
    Effect.succeed(({ enabled, bridgeUrl, token }) =>
      Effect.sync(() => {
        saveFeedbackSettings({ enabled, bridgeUrl, token });
      }),
    ),
  );
}

const FeedbackOverlayDef = Html.component({
  name: "FeedbackOverlay",
  props: Schema.Struct({ allowHide: Schema.optional(Schema.Boolean) }),
  model: FeedbackModel,
  message: FeedbackMessage,
  events: FeedbackEvents,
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
    readonly alt: boolean;
    readonly shift: boolean;
    readonly ctrl: boolean;
    readonly meta: boolean;
    readonly editable: boolean;
    readonly defaultPrevented: boolean;
  },
): FeedbackMessage | undefined => {
  if (input.defaultPrevented) return undefined;
  if (input.alt && input.shift && !input.ctrl && !input.meta && input.key.toLowerCase() === "f") {
    return FeedbackMessage.PressedToggleShortcut();
  }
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
      }).run(
        LoadFeedbackStatus.make({
          bridgeUrl: $.model.bridgeUrl,
          token: $.model.bridgeToken,
        }),
      )
    : $.evolve({ mode: "off", hovered: null, candidates: [], error: null, settingsOpen: false }),
);

/**
 * Click-to-feedback overlay: highlights hovered UI elements, captures DOM and
 * route context on click, and sends feedback to a local or remote T3 Code bridge.
 */
export const FeedbackOverlayNoDeps = FeedbackOverlayDef.make({
  init: () => {
    const saved = loadFeedbackSettings();
    return {
      mode: "off",
      hovered: null,
      candidates: [],
      selectedIndex: 0,
      draft: "",
      selectedThread: "",
      bridgeUrl: saved.bridgeUrl,
      bridgeToken: saved.token,
      settingsOpen: false,
      bridge: null,
      loadingStatus: false,
      sending: false,
      copied: false,
      error: null,
    };
  },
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
        settingsOpen: $.model.bridge !== null && !$.model.bridge.connected,
      }),
    SelectedAncestor: ($, { index }) =>
      $.evolve({ selectedIndex: clampIndex(index, $.model.candidates.length), copied: false }),
    UpdatedDraft: ($, { value }) => $.evolve({ draft: value, error: null, copied: false }),
    SelectedThread: ($, { value }) => $.evolve({ selectedThread: value, error: null }),
    ClickedRefreshStatus: ($) =>
      $.evolve({ loadingStatus: true, error: null }).run(
        LoadFeedbackStatus.make({
          bridgeUrl: $.model.bridgeUrl,
          token: $.model.bridgeToken,
        }),
      ),
    ClickedToggleSettings: ($) => $.evolve({ settingsOpen: !$.model.settingsOpen }),
    UpdatedBridgeUrl: ($, { value }) => $.evolve({ bridgeUrl: value, error: null }),
    UpdatedBridgeToken: ($, { value }) => $.evolve({ bridgeToken: value, error: null }),
    ClickedSaveSettings: ($) =>
      $.evolve({ loadingStatus: true, error: null, settingsOpen: false })
        .run(
          SaveFeedbackSettings.make({
            enabled: true,
            bridgeUrl: $.model.bridgeUrl,
            token: $.model.bridgeToken,
          }),
        )
        .run(
          LoadFeedbackStatus.make({
            bridgeUrl: $.model.bridgeUrl,
            token: $.model.bridgeToken,
          }),
        ),
    ClickedHideOverlay: ($) =>
      $.evolve({ mode: "off", hovered: null, candidates: [], settingsOpen: false })
        .run(
          SaveFeedbackSettings.make({
            enabled: false,
            bridgeUrl: $.model.bridgeUrl,
            token: $.model.bridgeToken,
          }),
        )
        .emit(FeedbackEvents.RequestedHide()),
    ClickedPickAgain: ($) =>
      $.evolve({ mode: "picking", hovered: null, candidates: [], error: null, copied: false }),
    ClickedClose: ($) =>
      $.evolve({
        mode: "off",
        hovered: null,
        candidates: [],
        error: null,
        copied: false,
        settingsOpen: false,
      }),
    RequestedSend: ($) => {
      const target = selectedCandidate($.model);
      const feedback = $.model.draft.trim();
      if (target === undefined || feedback === "" || $.model.sending) return $.model;
      if ($.model.bridge?.connected !== true) {
        return $.evolve({ error: "T3 Code session is not connected.", settingsOpen: true });
      }
      const createNewThread = $.model.selectedThread === NEW_THREAD_VALUE;
      const threadId = createNewThread
        ? null
        : $.model.selectedThread !== ""
          ? $.model.selectedThread
          : $.model.bridge.defaultThreadId;
      return $.evolve({ sending: true, error: null }).run(
        SendFeedback.make({
          bridgeUrl: $.model.bridgeUrl,
          token: $.model.bridgeToken,
          feedback,
          target,
          threadId,
          createNewThread,
        }),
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
        settingsOpen: connected ? false : $.model.settingsOpen,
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
  view: (h, model) => renderFeedbackOverlay(h, model, h.props.allowHide === true),
});

export const FeedbackOverlay = FeedbackOverlayNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      LoadFeedbackStatus.layer,
      SendFeedback.layer,
      CopyFeedbackPrompt.layer,
      SaveFeedbackSettings.layer,
    ),
  ),
);
