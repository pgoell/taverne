import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Cause, Duration, Effect, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Check, ChevronsDownUp, ChevronsUpDown, Copy, SlidersHorizontal, X } from "lucide";
import {
  type Reply_Origin,
  Reply_Prompt,
  type Reply_Shown,
  type Reply_ShownLore,
} from "../../../../api/generated.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { glass } from "../../../../components/ui/glass.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import { AppRoute } from "../../../../routes.ts";

const presetNames: Readonly<Record<string, string>> = {
  main: "Main prompt",
  nsfw: "Auxiliary prompt",
  jailbreak: "Post-history instructions",
  enhanceDefinitions: "Enhance definitions",
  charDescription: "Character description",
  charPersonality: "Character personality",
  scenario: "Scenario",
  personaDescription: "Persona",
  worldInfoBefore: "Lorebook, before character",
  worldInfoAfter: "Lorebook, after character",
  authorsNote: "Author's note",
  dialogueExamples: "Dialogue examples",
  chatHistory: "Chat history",
  summary: "Chat summary",
};

const depthRoleLabel: Readonly<Record<string, string>> = {
  "0": "system",
  "1": "user",
  "2": "assistant",
};

const partLabel = (part: string): string => {
  const match = /^customDepthWI_\d+_(\d+)$/.exec(part);
  if (match !== null) {
    const role = depthRoleLabel[match[1] ?? ""];
    return role === undefined || role === "system" ? "Lorebook" : `Lorebook (${role})`;
  }
  if (part === "2_floating_prompt") return "Author's note";
  if (part === "3_vectors") return "Chat memory";
  if (part === "4_vectors_data_bank") return "Data Bank";
  if (part === "1_memory") return "Chat summary";
  if (part === "persona_description") return "Persona";
  if (part === "depth_prompt" || part.startsWith("depth_prompt_")) return "Character depth prompt";
  return part;
};

/** What put a message in the prompt, in words. */
export const originLabel = (origin: Reply_Origin): string => {
  switch (origin.kind) {
    case "prompt":
      return presetNames[origin.identifier] ?? origin.identifier;
    case "new_chat":
      return "Start of the chat";
    case "new_example_chat":
      return "Start of an example";
    case "example":
      return `Example ${origin.block + 1}`;
    case "chat_message":
      return `Message #${origin.index}`;
    case "at_depth":
      return origin.parts.length > 0
        ? `At depth ${origin.depth} - ${origin.parts.map(partLabel).join(", ")}`
        : `At depth ${origin.depth}`;
    case "empty_user_message":
      return "Empty user message";
    case "continue_nudge":
      return "Continue nudge";
    case "continue_prefill":
      return `Continuing #${origin.index}`;
    case "assistant_prefill":
      return "Assistant prefill";
    case "quiet_prompt":
      return "Quiet prompt";
    case "tool_calls":
      return `Tool calls of #${origin.index}`;
    case "tool_result":
      return `Tool result of #${origin.index}`;
  }
};

const roleTone: Readonly<Record<string, string>> = {
  system: "text-muted-foreground",
  user: "text-dialogue",
  assistant: "text-primary",
};

const PromptPanelProps = Schema.Struct({
  prompt: Schema.NullOr(Reply_Prompt),
  error: Schema.NullOr(Schema.String),
  total: Schema.Number,
});

const PromptPanelModel = Schema.Struct({
  expanded: Schema.Boolean,
  filter: Schema.String,
  copied: Schema.Boolean,
});
type PromptPanelModel = typeof PromptPanelModel.Type;

const PromptPanelMessage = UiSchema.TaggedEnum({
  ClickedClose: {},
  ClickedToggleAll: {},
  UpdatedFilter: { text: Schema.String },
  ClickedCopy: { text: Schema.String },
  CompletedCopyReset: {},
});
type PromptPanelMessage = typeof PromptPanelMessage.Type;

const PromptPanelEvents = UiSchema.TaggedEnum({
  RequestedClose: {},
});

class CopyPrompt extends Command.Service<CopyPrompt>()("chat/CopyPrompt", {
  args: { text: Schema.String },
  success: PromptPanelMessage,
}) {
  static readonly layer = this.toLayer(
    Effect.succeed(({ text }) =>
      Effect.tryPromise(() => navigator.clipboard.writeText(text)).pipe(
        Effect.ignore,
        Effect.andThen(Effect.sleep(Duration.seconds(1.5))),
        Effect.as(PromptPanelMessage.CompletedCopyReset()),
      ),
    ),
  );
}

const PromptPanelDef = Html.component({
  name: "PromptPanel",
  props: PromptPanelProps,
  model: PromptPanelModel,
  message: PromptPanelMessage,
  events: PromptPanelEvents,
});

type H = Html.H<PromptPanelMessage>;

const labelOf = (shown: Reply_Shown, total: number) =>
  shown.source.kind === "chat_message" && shown.source.index >= total
    ? "Your draft"
    : originLabel(shown.source);

const fullTextOf = (prompt: Reply_Prompt, total: number) =>
  typeof prompt.text === "string"
    ? prompt.text
    : prompt.messages
        .map((shown) => `### [${shown.role}] ${labelOf(shown, total)}\n${shown.content}`)
        .join("\n\n");

const visibleStop = (stop: string) => stop.replaceAll("\n", "↵").replaceAll("\t", "⇥");

const Budget = (h: H, prompt: Reply_Prompt) => {
  const budget = prompt.max_context;
  const ratio = budget > 0 ? Math.min(1, prompt.tokens / budget) : 0;
  const percent = Math.round(ratio * 100);
  const barTone =
    typeof prompt.exceeded === "string" || ratio >= 0.95
      ? "bg-destructive"
      : ratio >= 0.8
        ? "bg-dialogue"
        : "bg-primary";
  return h.div
    .class(cn("flex flex-col gap-1.5"))
    .children(
      h.div
        .class(cn("flex items-baseline justify-between gap-3 text-sm"))
        .children(
          h.span.class(cn("truncate text-muted-foreground")).children(prompt.model || "No model"),
          h.span
            .class(cn("shrink-0 text-xs font-semibold tabular-nums"))
            .children(
              budget > 0
                ? `${prompt.tokens.toLocaleString()} / ${budget.toLocaleString()} (${percent}%)`
                : `${prompt.tokens.toLocaleString()} tokens`,
            ),
        ),
      budget > 0 &&
        h.div
          .class(cn("h-1.5 w-full overflow-hidden rounded-full bg-muted"))
          .children(
            h.div
              .class(cn("h-full rounded-full transition-all", barTone))
              .style({ width: `${percent}%` }),
          ),
    );
};

const ShownRow = (h: H, shown: Reply_Shown, total: number, expanded: boolean, cached: boolean) => {
  const label = labelOf(shown, total);
  return h.details
    .class(
      cn("group rounded-md border bg-black/15", cached ? "border-primary/35" : "border-border"),
    )
    .attr("open", expanded ? "" : undefined)
    .children(
      h.summary
        .class(cn("flex cursor-pointer list-none items-center gap-2 px-3 py-2 text-sm select-none"))
        .children(
          h.span
            .class(cn("w-20 shrink-0 text-xs uppercase tracking-wide", roleTone[shown.role]))
            .children(shown.role),
          h.span.class(cn("min-w-0 flex-1 truncate")).attr("title", label).children(label),
          cached &&
            h.span
              .class(
                cn("shrink-0 rounded-full bg-primary/15 px-1.5 py-0.5 text-[10px] text-primary"),
              )
              .attr("title", "Inside the cached prompt prefix")
              .children("cached"),
          h.span
            .class(cn("shrink-0 text-xs text-muted-foreground tabular-nums"))
            .children(`${shown.tokens}`),
        ),
      h.div.class(cn("relative border-t border-border")).children(
        h.button
          .class(
            cn(
              "absolute top-1.5 right-1.5 flex size-8 items-center justify-center rounded bg-background/80 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-6",
            ),
          )
          .attrs({ type: "button", "aria-label": `Copy ${label}`, title: "Copy section" })
          .on("click", PromptPanelMessage.ClickedCopy({ text: shown.content }))
          .children(Icon(h, Copy, "size-3")),
        h.pre
          .class(
            cn(
              "max-h-80 overflow-y-auto px-3 py-2 pr-9 font-sans text-xs leading-5 whitespace-pre-wrap text-muted-foreground",
            ),
          )
          .children(shown.content === "" ? "(empty)" : shown.content),
      ),
    );
};

const TextPromptBody = (h: H, text: string, stops: ReadonlyArray<string>) => [
  stops.length > 0 &&
    h.div
      .class(cn("flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground"))
      .children(
        h.span.class(cn("shrink-0")).children("Stop strings:"),
        ...stops.map((stop) =>
          h.code
            .class(
              cn("rounded border border-border bg-black/25 px-1.5 py-0.5 font-mono text-[11px]"),
            )
            .children(visibleStop(stop)),
        ),
      ),
  h.pre
    .class(
      cn(
        "flex-1 overflow-y-auto rounded-md border border-border bg-black/20 p-3 font-mono text-xs leading-5 whitespace-pre-wrap text-muted-foreground",
      ),
    )
    .children(text === "" ? "(empty)" : text),
];

const Toolbar = (h: H, prompt: Reply_Prompt, model: PromptPanelModel, total: number) => {
  const isText = typeof prompt.text === "string";
  return h.div.class(cn("flex flex-wrap items-center gap-1.5")).children(
    !isText &&
      h.input
        .class(
          cn(
            "h-9 min-w-36 flex-1 rounded-md border border-border bg-input px-2.5 text-base outline-none focus:border-primary/50 placeholder:text-muted-foreground sm:h-8 sm:text-xs",
          ),
        )
        .attrs({ type: "search", placeholder: "Filter sections…", "aria-label": "Filter prompt" })
        .value(model.filter)
        .on("input", ({ value }) => PromptPanelMessage.UpdatedFilter({ text: value })),
    !isText &&
      h.button
        .class(
          cn(
            "flex h-9 shrink-0 items-center gap-1 rounded-md border border-border px-2.5 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:h-8 sm:px-2",
          ),
        )
        .attrs({
          type: "button",
          title: model.expanded ? "Collapse all sections" : "Expand all sections",
        })
        .on("click", PromptPanelMessage.ClickedToggleAll())
        .children(
          Icon(h, model.expanded ? ChevronsDownUp : ChevronsUpDown, "size-3.5"),
          model.expanded ? "Collapse" : "Expand",
        ),
    h.button
      .class(
        cn(
          "flex h-9 shrink-0 items-center gap-1 rounded-md border border-border px-2.5 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:h-8 sm:px-2",
          isText && "ml-auto",
        ),
      )
      .attrs({ type: "button", title: "Copy the entire prompt" })
      .on("click", PromptPanelMessage.ClickedCopy({ text: fullTextOf(prompt, total) }))
      .children(Icon(h, model.copied ? Check : Copy, "size-3.5"), model.copied ? "Copied" : "Copy"),
  );
};

const CacheDivider = (h: H, tokens: number) =>
  h.div
    .class(cn("my-1 flex items-center gap-2 text-[11px] text-primary"))
    .attr("title", "Messages above this line are marked for provider prompt caching")
    .children(
      h.span.class(cn("h-px flex-1 bg-primary/40")),
      h.span
        .class(cn("shrink-0 font-medium"))
        .children(`Cached prefix - ${tokens.toLocaleString()}t`),
      h.span.class(cn("h-px flex-1 bg-primary/40")),
    );

const LoreSummary = (h: H, lore: ReadonlyArray<Reply_ShownLore>, overBudget: boolean) =>
  (lore.length > 0 || overBudget) &&
  h.details.class(cn("rounded-md border border-border bg-black/15")).children(
    h.summary
      .class(
        cn(
          "flex cursor-pointer list-none items-center justify-between gap-2 px-3 py-2 text-xs select-none",
        ),
      )
      .children(
        h.span
          .class(cn("font-medium text-foreground"))
          .children(`Activated lorebook entries (${lore.length})`),
        overBudget
          ? h.span.class(cn("text-dialogue")).children("Budget full")
          : h.span
              .class(cn("text-muted-foreground tabular-nums"))
              .children(`${lore.reduce((sum, item) => sum + item.tokens, 0)}t`),
      ),
    h.div.class(cn("flex flex-col gap-1 border-t border-border px-3 py-2 text-xs")).children(
      overBudget &&
        h.p
          .class(cn("mb-1 rounded bg-dialogue/15 px-2 py-1 text-dialogue"))
          .children("World info token budget reached; lower-priority entries were skipped."),
      ...lore.map((item) =>
        h.div.class(cn("flex items-center justify-between gap-2")).children(
          h.span.class(cn("min-w-0 truncate")).children(
            h.a
              .class(cn("text-primary hover:underline"))
              .attr("href", AppRoute.print(AppRoute.Worlds({ search: { name: item.book } })))
              .children(item.book),
            ` - ${item.title || `#${item.uid}`}`,
          ),
          h.span
            .class(cn("shrink-0 text-muted-foreground tabular-nums"))
            .children(`${item.place} - ${item.tokens}t`),
        ),
      ),
    ),
  );

const Body = (h: H, prompt: Reply_Prompt, model: PromptPanelModel, total: number) => {
  const needle = model.filter.trim().toLowerCase();
  const cachedUntil = typeof prompt.cached_until === "number" ? prompt.cached_until : null;
  const cachedTokens =
    cachedUntil === null
      ? 0
      : prompt.messages.slice(0, cachedUntil + 1).reduce((sum, item) => sum + item.tokens, 0);
  const indexed = prompt.messages.map((shown, index) => ({ shown, index }));
  const messages =
    needle === ""
      ? indexed
      : indexed.filter(
          ({ shown }) =>
            labelOf(shown, total).toLowerCase().includes(needle) ||
            shown.role.toLowerCase().includes(needle) ||
            shown.content.toLowerCase().includes(needle),
        );
  return [
    Budget(h, prompt),
    LoreSummary(h, prompt.lore, prompt.lore_over_budget),
    Toolbar(h, prompt, model, total),
    typeof prompt.exceeded === "string" &&
      h.p
        .class(cn("rounded-md bg-destructive/15 px-3 py-2 text-xs text-destructive"))
        .children(
          `The context budget ran out at ${presetNames[prompt.exceeded] ?? prompt.exceeded}; what came after it is left out.`,
        ),
    ...prompt.left_out.map((left) =>
      h.p
        .class(cn("rounded-md bg-muted px-3 py-2 text-xs text-muted-foreground"))
        .children(`An attachment of message #${left.message} is left out: ${left.reason}`),
    ),
    ...(typeof prompt.text === "string"
      ? TextPromptBody(h, prompt.text, prompt.stops)
      : messages.length === 0
        ? [
            h.p
              .class(cn("py-4 text-center text-xs text-muted-foreground"))
              .children(needle === "" ? "This prompt is empty." : "No sections match that filter."),
          ]
        : messages.flatMap(({ shown, index }) => [
            ShownRow(h, shown, total, model.expanded, cachedUntil !== null && index <= cachedUntil),
            needle === "" && cachedUntil === index ? CacheDivider(h, cachedTokens) : undefined,
          ])),
  ];
};

const PromptPanelInner = PromptPanelDef.make({
  init: () => ({ expanded: false, filter: "", copied: false }),
  update: {
    ClickedClose: ($) => $.emit(PromptPanelEvents.RequestedClose()),
    ClickedToggleAll: ($) => $.evolve({ expanded: (open) => !open }),
    UpdatedFilter: ($, { text }) => $.evolve({ filter: text }),
    ClickedCopy: ($, { text }) => $.evolve({ copied: true }).run(CopyPrompt.make({ text })),
    CompletedCopyReset: ($) => $.evolve({ copied: false }),
  },
  view: (h, model) => {
    const { prompt, error, total } = h.props;
    return h.aside
      .class(
        cn(
          glass,
          "fixed inset-0 z-30 flex flex-col overflow-hidden max-lg:bg-background max-sm:rounded-none max-sm:border-0 max-sm:pt-[env(safe-area-inset-top)] max-sm:pb-[env(safe-area-inset-bottom)] sm:inset-2 sm:left-auto sm:w-[28rem] lg:static lg:inset-auto lg:w-[28rem] lg:shrink-0",
        ),
      )
      .attr("aria-label", "Prompt")
      .children(
        h.header
          .class(cn("flex h-14 shrink-0 items-center gap-2 border-b border-border px-4"))
          .children(
            h.h2.class(cn("truncate font-serif text-lg")).children("Next prompt"),
            h.span
              .class(cn("hidden text-xs text-muted-foreground sm:inline"))
              .children("with your draft, not sent"),
            h.a
              .class(
                cn(
                  "ml-auto flex size-10 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-8",
                ),
              )
              .attrs({
                href: AppRoute.print(AppRoute.Settings({ search: { section: "prompts" } })),
                title: "Edit prompt order in Settings",
                "aria-label": "Edit prompt order",
              })
              .children(Icon(h, SlidersHorizontal, "size-4")),
            h.button
              .class(
                cn(
                  "flex size-10 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-8",
                ),
              )
              .attrs({ type: "button", "aria-label": "Close prompt" })
              .on("click", PromptPanelMessage.ClickedClose())
              .children(Icon(h, X, "size-4")),
          ),
        h.div
          .class(cn("flex flex-1 flex-col gap-2 overflow-y-auto p-4"))
          .children(
            ...(error !== null
              ? [
                  h.p
                    .class(cn("rounded-md bg-destructive/15 px-3 py-2 text-sm text-destructive"))
                    .attr("role", "alert")
                    .children(error),
                ]
              : prompt !== null
                ? Body(h, prompt, model, total)
                : [h.p.class(cn("text-sm text-muted-foreground")).children("Building…")]),
          ),
      );
  },
});

const PromptPanelComponent = PromptPanelInner.pipe(Component.provide(CopyPrompt.layer));

/** Extracts a readable failure string from a failed `ReadPrompt` query result. */
const failureText = (prompt: AsyncResult.AsyncResult<Reply_Prompt, string>): string | null => {
  if (!AsyncResult.isFailure(prompt)) return null;
  const squashed = Cause.squash(prompt.cause);
  return typeof squashed === "string" && squashed.trim() !== ""
    ? squashed
    : "The prompt could not be built.";
};

/** The right column while inspecting: the prompt the next reply would be sent. */
export const PromptPanel = <M>(
  h: Html.H<M>,
  prompt: AsyncResult.AsyncResult<Reply_Prompt, string>,
  total: number,
  onClose: M,
) =>
  PromptPanelComponent(h, {
    key: "prompt-panel",
    props: {
      prompt: AsyncResult.isSuccess(prompt) ? prompt.value : null,
      error: failureText(prompt),
      total,
    },
    onEmit: { RequestedClose: () => onClose },
  });
