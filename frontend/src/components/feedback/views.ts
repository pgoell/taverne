import { Component, Mount, UiSchema } from "@effect/ui";
import type { Html } from "@effect/ui/html";
import { Effect, Schema } from "effect";
import { Check, Copy, Crosshair, MessageSquarePlus, RefreshCw, Send, Settings, X } from "lucide";
import { cn } from "../ui/cn.ts";
import { Icon } from "../ui/Icon.ts";
import {
  ElementPicker,
  ElementRect,
  FEEDBACK_ATTR,
  type PickerEvent,
  popoverPosition,
  TargetSummary,
} from "./inspect.ts";

/** Sentinel option value requesting the bridge to start a new T3 Code session. */
export const NEW_THREAD_VALUE = "__new__";

const POPOVER_WIDTH = 368;
const POPOVER_HEIGHT = 320;

/** Summary of a T3 Code thread available as a feedback destination. */
export const FeedbackThread = Schema.Struct({
  threadId: Schema.String,
  title: Schema.String,
  status: Schema.String,
  isCurrent: Schema.Boolean,
});
export type FeedbackThread = typeof FeedbackThread.Type;

/** Messages handled by [`FeedbackOverlayNoDeps`]. */
export const FeedbackMessage = UiSchema.TaggedEnum({
  ClickedToggle: {},
  PressedToggleShortcut: {},
  PressedEscape: {},
  PressedStepAncestor: { delta: Schema.Number },
  HoveredElement: { label: Schema.String, rect: ElementRect },
  ClearedHover: {},
  PickedElement: { candidates: Schema.Array(TargetSummary) },
  SelectedAncestor: { index: Schema.Number },
  UpdatedDraft: { value: Schema.String },
  SelectedThread: { value: Schema.String },
  ClickedRefreshStatus: {},
  ClickedToggleSettings: {},
  UpdatedBridgeUrl: { value: Schema.String },
  UpdatedBridgeToken: { value: Schema.String },
  ClickedSaveSettings: {},
  ClickedHideOverlay: {},
  ClickedPickAgain: {},
  ClickedClose: {},
  RequestedSend: {},
  ClickedCopy: {},
  CompletedCopy: {},
  SucceededLoadStatus: {
    connected: Schema.Boolean,
    defaultThreadId: Schema.NullOr(Schema.String),
    threads: Schema.Array(FeedbackThread),
    reason: Schema.String,
  },
  FailedLoadStatus: { reason: Schema.String },
  SucceededSend: {
    threadId: Schema.NullOr(Schema.String),
    title: Schema.NullOr(Schema.String),
    created: Schema.Boolean,
  },
  FailedSend: { error: Schema.String },
});
export type FeedbackMessage = typeof FeedbackMessage.Type;

/** Model shape shared between [`FeedbackOverlayNoDeps`] and its view helpers. */
export const FeedbackModel = Schema.Struct({
  mode: Schema.Literals(["off", "picking", "composing"]),
  hovered: Schema.NullOr(Schema.Struct({ label: Schema.String, rect: ElementRect })),
  candidates: Schema.Array(TargetSummary),
  selectedIndex: Schema.Number,
  draft: Schema.String,
  selectedThread: Schema.String,
  bridgeUrl: Schema.String,
  bridgeToken: Schema.String,
  settingsOpen: Schema.Boolean,
  bridge: Schema.NullOr(
    Schema.Struct({
      connected: Schema.Boolean,
      defaultThreadId: Schema.NullOr(Schema.String),
      threads: Schema.Array(FeedbackThread),
      reason: Schema.String,
    }),
  ),
  loadingStatus: Schema.Boolean,
  sending: Schema.Boolean,
  copied: Schema.Boolean,
  error: Schema.NullOr(Schema.String),
});
export type FeedbackModel = typeof FeedbackModel.Type;

/** Focuses the feedback textarea as soon as the composer popover opens. */
export const FocusFeedbackInput = Mount.make(
  "FocusFeedbackInput",
  {},
  (node: HTMLTextAreaElement) =>
    Effect.sync(() => {
      node.focus();
    }).pipe(Effect.as(Component.noop)),
);

type H = Html.H<FeedbackMessage>;

/** Returns the active target summary from the candidate chain. */
export const selectedCandidate = (model: FeedbackModel): TargetSummary | undefined =>
  model.candidates[model.selectedIndex] ?? model.candidates[0];

const activeThreadTitle = (model: FeedbackModel): string => {
  if (model.selectedThread === NEW_THREAD_VALUE) return "New T3 session";
  const match = model.bridge?.threads.find((thread) => thread.threadId === model.selectedThread);
  if (match !== undefined) return match.title;
  return model.bridge?.connected === true ? "Current T3 session" : "T3 disconnected";
};

const mapPickerEvent = (event: PickerEvent): FeedbackMessage => {
  switch (event._tag) {
    case "Hovered":
      return FeedbackMessage.HoveredElement({ label: event.label, rect: event.rect });
    case "ClearedHover":
      return FeedbackMessage.ClearedHover();
    case "Picked":
      return FeedbackMessage.PickedElement({ candidates: event.candidates });
  }
};

const HighlightBox = (h: H, label: string, rect: ElementRect) => {
  const tagAbove = rect.y >= 30;
  return h.div
    .class(
      cn(
        "pointer-events-none fixed z-40 rounded-md bg-primary/10 ring-2 ring-primary transition-[left,top,width,height] duration-75",
      ),
    )
    .attr(FEEDBACK_ATTR, "highlight")
    .style({
      left: `${rect.x}px`,
      top: `${rect.y}px`,
      width: `${Math.max(4, rect.width)}px`,
      height: `${Math.max(4, rect.height)}px`,
    })
    .children(
      h.span
        .class(
          cn(
            "absolute left-0 max-w-72 truncate rounded-md border border-primary/40 bg-popover px-2 py-0.5 font-mono text-[11px] font-medium text-foreground shadow-lg backdrop-blur-md",
            tagAbove ? "-top-7" : "top-full mt-1.5",
          ),
        )
        .children(label),
    );
};

const PickingBanner = (h: H, model: FeedbackModel) =>
  h.div
    .class(
      cn(
        "fixed top-3 left-1/2 z-50 flex max-w-[calc(100vw-1.5rem)] -translate-x-1/2 items-center gap-2.5 rounded-full border border-primary/40 bg-popover px-3.5 py-1.5 text-xs text-foreground shadow-xl backdrop-blur-xl",
      ),
    )
    .attr(FEEDBACK_ATTR, "banner")
    .attr("role", "status")
    .children(
      h.span.class(
        cn(
          "size-2 shrink-0 rounded-full",
          model.bridge?.connected === true ? "bg-positive" : "bg-muted-foreground",
        ),
      ),
      h.span
        .class(cn("truncate font-medium"))
        .children(`Click any element · ${activeThreadTitle(model)}`),
      h.button
        .class(
          cn(
            "inline-flex items-center gap-1 rounded-full bg-secondary px-2 py-0.5 text-[11px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
          ),
        )
        .attrs({ type: "button", title: "Exit feedback mode (Esc)" })
        .on("click", FeedbackMessage.ClickedClose())
        .children(Icon(h, X, "size-3"), "Esc"),
    );

const AncestorBar = (h: H, candidates: ReadonlyArray<TargetSummary>, selectedIndex: number) =>
  h.div
    .class(cn("flex flex-wrap items-center gap-1"))
    .attr("aria-label", "Element hierarchy")
    .children(
      ...candidates.map((candidate, index) =>
        h.button
          .class(
            cn(
              "max-w-36 truncate rounded-md border px-1.5 py-0.5 font-mono text-[11px] transition-colors",
              index === selectedIndex
                ? "border-primary bg-primary/15 text-foreground"
                : "border-border bg-secondary text-muted-foreground hover:bg-accent hover:text-foreground",
            ),
          )
          .attrs({ type: "button", title: candidate.selector })
          .on("click", FeedbackMessage.SelectedAncestor({ index }))
          .children(candidate.tag),
      ),
    );

const SessionRow = (h: H, model: FeedbackModel) => {
  const connected = model.bridge?.connected === true;
  const threads = model.bridge?.threads ?? [];
  return h.div.class(cn("flex items-center gap-1.5")).children(
    h.span
      .class(cn("size-2 shrink-0 rounded-full", connected ? "bg-positive" : "bg-muted-foreground"))
      .attr("title", connected ? "Connected to T3 Code" : "T3 Code not connected"),
    h.select
      .class(
        cn(
          "min-w-0 flex-1 rounded-md border border-border bg-input px-2 py-1 text-xs text-foreground outline-none focus-visible:border-primary",
        ),
      )
      .attr("aria-label", "Target T3 session")
      .disabled(!connected || model.sending)
      .prop("value", model.selectedThread)
      .on("change", ({ value }) => FeedbackMessage.SelectedThread({ value }))
      .children(
        ...(connected
          ? [
              ...threads.map((thread) =>
                h.option
                  .attr("value", thread.threadId)
                  .children(thread.isCurrent ? `This session · ${thread.title}` : thread.title),
              ),
              h.option.attr("value", NEW_THREAD_VALUE).children("+ New T3 session"),
            ]
          : [h.option.attr("value", "").children("Not connected to T3 Code")]),
      ),
    h.button
      .class(
        cn(
          "flex size-7 shrink-0 items-center justify-center rounded-md border border-border bg-secondary text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:opacity-50",
        ),
      )
      .attrs({
        type: "button",
        title: "Refresh T3 sessions",
        "aria-label": "Refresh T3 sessions",
      })
      .disabled(model.loadingStatus || model.sending)
      .on("click", FeedbackMessage.ClickedRefreshStatus())
      .children(Icon(h, RefreshCw, cn("size-3.5", model.loadingStatus && "animate-spin"))),
    h.button
      .class(
        cn(
          "flex size-7 shrink-0 items-center justify-center rounded-md border transition-colors",
          model.settingsOpen
            ? "border-primary bg-primary/15 text-foreground"
            : "border-border bg-secondary text-muted-foreground hover:bg-accent hover:text-foreground",
        ),
      )
      .attrs({
        type: "button",
        title: "Bridge connection settings",
        "aria-label": "Bridge connection settings",
      })
      .on("click", FeedbackMessage.ClickedToggleSettings())
      .children(Icon(h, Settings, "size-3.5")),
  );
};

const BridgeSettingsPanel = (h: H, model: FeedbackModel, allowHide: boolean) =>
  h.div
    .class(cn("flex flex-col gap-1.5 rounded-lg border border-border bg-secondary p-2 text-xs"))
    .children(
      h.input
        .class(
          cn(
            "w-full rounded-md border border-border bg-input px-2 py-1 font-mono text-[11px] text-foreground placeholder:text-muted-foreground outline-none focus-visible:border-primary",
          ),
        )
        .attrs({
          type: "url",
          placeholder: "Bridge URL (blank = local Vite, or http://127.0.0.1:4319)",
          "aria-label": "Bridge URL",
        })
        .prop("value", model.bridgeUrl)
        .on("input", ({ value }) => FeedbackMessage.UpdatedBridgeUrl({ value })),
      h.input
        .class(
          cn(
            "w-full rounded-md border border-border bg-input px-2 py-1 font-mono text-[11px] text-foreground placeholder:text-muted-foreground outline-none focus-visible:border-primary",
          ),
        )
        .attrs({
          type: "password",
          placeholder: "Bridge token (needed for remote origins)",
          "aria-label": "Bridge token",
        })
        .prop("value", model.bridgeToken)
        .on("input", ({ value }) => FeedbackMessage.UpdatedBridgeToken({ value })),
      h.div
        .class(cn("flex items-center justify-between gap-2 pt-0.5"))
        .children(
          allowHide
            ? h.button
                .class(
                  cn(
                    "text-[11px] text-muted-foreground underline-offset-2 hover:text-foreground hover:underline",
                  ),
                )
                .attr("type", "button")
                .on("click", FeedbackMessage.ClickedHideOverlay())
                .children("Hide feedback button")
            : h.span.class(cn("text-[11px] text-muted-foreground")).children("Dev HMR active"),
          h.button
            .class(
              cn(
                "rounded-md bg-primary px-2.5 py-1 text-[11px] font-semibold text-primary-foreground transition-colors hover:bg-primary/90",
              ),
            )
            .attr("type", "button")
            .on("click", FeedbackMessage.ClickedSaveSettings())
            .children("Save & connect"),
        ),
    );

const ComposerPopover = (h: H, model: FeedbackModel, target: TargetSummary, allowHide: boolean) => {
  const pos = popoverPosition(target.rect, target.viewport, {
    width: POPOVER_WIDTH,
    height: POPOVER_HEIGHT,
  });
  const connected = model.bridge?.connected === true;
  const canSend = connected && !model.sending && model.draft.trim() !== "";
  const showOfflineReason =
    model.bridge !== null && !model.bridge.connected && model.bridge.reason !== "";
  return h.section
    .class(
      cn(
        "fixed z-50 flex w-[23rem] max-w-[calc(100vw-1.5rem)] flex-col gap-2.5 rounded-xl border border-border bg-popover p-3 text-foreground shadow-2xl backdrop-blur-xl",
      ),
    )
    .attrs({
      [FEEDBACK_ATTR]: "popover",
      role: "dialog",
      "aria-label": "Send UI feedback",
    })
    .style({ left: `${pos.left}px`, top: `${pos.top}px` })
    .children(
      h.div.class(cn("flex items-start justify-between gap-2")).children(
        h.div
          .class(cn("min-w-0 flex-1"))
          .children(
            h.p
              .class(cn("truncate font-mono text-xs font-semibold text-foreground"))
              .attr("title", target.label)
              .children(target.label),
            h.p
              .class(cn("truncate font-mono text-[11px] text-muted-foreground"))
              .attr("title", target.selector)
              .children(`${target.route} · ${target.rect.width}×${target.rect.height}`),
          ),
        h.div.class(cn("flex shrink-0 items-center gap-1")).children(
          h.button
            .class(
              cn(
                "flex size-7 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
              ),
            )
            .attrs({
              type: "button",
              title: "Pick another element",
              "aria-label": "Pick another element",
            })
            .on("click", FeedbackMessage.ClickedPickAgain())
            .children(Icon(h, Crosshair, "size-3.5")),
          h.button
            .class(
              cn(
                "flex size-7 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
              ),
            )
            .attrs({ type: "button", title: "Close (Esc)", "aria-label": "Close" })
            .on("click", FeedbackMessage.ClickedClose())
            .children(Icon(h, X, "size-3.5")),
        ),
      ),
      model.candidates.length > 1 && AncestorBar(h, model.candidates, model.selectedIndex),
      SessionRow(h, model),
      model.settingsOpen && BridgeSettingsPanel(h, model, allowHide),
      showOfflineReason &&
        h.p
          .class(
            cn(
              "rounded-md border border-border bg-secondary px-2.5 py-1.5 text-[11px] text-muted-foreground",
            ),
          )
          .children(model.bridge.reason),
      h.textarea
        .class(
          cn(
            "min-h-20 w-full resize-y rounded-lg border border-border bg-input px-2.5 py-2 text-sm text-foreground placeholder:text-muted-foreground outline-none focus-visible:border-primary",
          ),
        )
        .attrs({
          rows: "3",
          placeholder: "Describe the change you want… (Ctrl+Enter to send)",
          "aria-label": "Feedback for selected element",
        })
        .disabled(model.sending)
        .prop("value", model.draft)
        .onMount(FocusFeedbackInput({}))
        .on("input", ({ value }) => FeedbackMessage.UpdatedDraft({ value }))
        .on(
          "keydown",
          ({ key, ctrl, meta }) =>
            key === "Enter" && (ctrl || meta) ? FeedbackMessage.RequestedSend() : undefined,
          { preventDefault: true },
        ),
      model.error !== null &&
        h.p
          .class(
            cn(
              "rounded-md border border-destructive/40 bg-secondary px-2.5 py-1.5 text-xs text-destructive",
            ),
          )
          .attr("role", "alert")
          .children(model.error),
      h.div.class(cn("flex items-center justify-between gap-2")).children(
        h.button
          .class(
            cn(
              "inline-flex h-8 items-center gap-1.5 rounded-md border border-border bg-secondary px-2.5 text-xs font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:opacity-50",
            ),
          )
          .attrs({ type: "button", title: "Copy structured feedback prompt" })
          .disabled(model.draft.trim() === "")
          .on("click", FeedbackMessage.ClickedCopy())
          .children(
            Icon(h, model.copied ? Check : Copy, "size-3.5"),
            model.copied ? "Copied" : "Copy prompt",
          ),
        h.button
          .class(
            cn(
              "inline-flex h-8 items-center gap-1.5 rounded-md bg-primary px-3 text-xs font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:opacity-50",
            ),
          )
          .attr("type", "button")
          .disabled(!canSend)
          .on("click", FeedbackMessage.RequestedSend())
          .children(Icon(h, Send, "size-3.5"), model.sending ? "Sending…" : "Send to session"),
      ),
    );
};

const TriggerButton = (h: H, mode: FeedbackModel["mode"]) => {
  const active = mode !== "off";
  return h.button
    .class(
      cn(
        "fixed right-3 bottom-3 z-50 inline-flex h-9 items-center gap-1.5 rounded-full border px-3 text-xs font-medium shadow-xl backdrop-blur-xl transition-colors max-md:bottom-16",
        active
          ? "border-primary bg-primary text-primary-foreground hover:bg-primary/90"
          : "border-border bg-glass-strong text-muted-foreground hover:border-primary/40 hover:text-foreground",
      ),
    )
    .attrs({
      [FEEDBACK_ATTR]: "trigger",
      type: "button",
      "aria-pressed": active ? "true" : "false",
      title: active ? "Exit feedback mode (Alt+Shift+F)" : "Click-to-feedback mode (Alt+Shift+F)",
    })
    .on("click", FeedbackMessage.ClickedToggle())
    .children(
      Icon(h, active ? Crosshair : MessageSquarePlus, "size-3.5"),
      h.span.class(cn("hidden sm:inline")).children(active ? "Feedback on" : "Feedback"),
    );
};

/** Renders the highlight frame, top banner, anchored composer popover, and toggle trigger. */
export const renderFeedbackOverlay = (h: H, model: FeedbackModel, allowHide: boolean) => {
  const picked = model.mode === "composing" ? selectedCandidate(model) : undefined;
  return h.div
    .class(cn("contents"))
    .attr(FEEDBACK_ATTR, "root")
    .children(
      model.mode === "picking" &&
        h.div
          .class(cn("hidden"))
          .attr(FEEDBACK_ATTR, "picker-host")
          .onMount(ElementPicker({}).pipe(Mount.map(mapPickerEvent))),
      model.mode === "picking" && PickingBanner(h, model),
      model.mode === "picking" &&
        model.hovered !== null &&
        HighlightBox(h, model.hovered.label, model.hovered.rect),
      picked !== undefined && HighlightBox(h, picked.label, picked.rect),
      picked !== undefined && ComposerPopover(h, model, picked, allowHide),
      TriggerButton(h, model.mode),
    );
};
