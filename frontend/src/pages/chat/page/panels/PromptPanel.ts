import type { Html } from "@effect/ui/html";
import { AsyncResult } from "effect/reactivity";
import { X } from "lucide";
import type { Reply_Origin, Reply_Prompt, Reply_Shown } from "../../../../api/generated.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { glass } from "../../../../components/ui/glass.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import { ChatPageMessage } from "../../actions.ts";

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
  dialogueExamples: "Dialogue examples",
  chatHistory: "Chat history",
  summary: "Chat summary",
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
      return `At depth ${origin.depth}`;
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

const Shown = (h: Html.H<ChatPageMessage>, shown: Reply_Shown, total: number) =>
  h.details
    .class(cn("group rounded-md border border-border bg-black/15"))
    .children(
      h.summary
        .class(cn("flex cursor-pointer list-none items-center gap-2 px-3 py-2 text-sm select-none"))
        .children(
          h.span
            .class(cn("w-16 shrink-0 text-xs uppercase tracking-wide", roleTone[shown.role]))
            .children(shown.role),
          h.span
            .class(cn("min-w-0 flex-1 truncate"))
            .children(
              shown.source.kind === "chat_message" && shown.source.index >= total
                ? "Your draft"
                : originLabel(shown.source),
            ),
          h.span
            .class(cn("shrink-0 text-xs text-muted-foreground tabular-nums"))
            .children(`${shown.tokens}`),
        ),
      h.pre
        .class(
          cn(
            "max-h-80 overflow-y-auto border-t border-border px-3 py-2 font-sans text-xs leading-5 whitespace-pre-wrap text-muted-foreground",
          ),
        )
        .children(shown.content === "" ? "(empty)" : shown.content),
    );

const Body = (h: Html.H<ChatPageMessage>, prompt: Reply_Prompt, total: number) => [
  h.div
    .class(cn("flex items-baseline justify-between gap-3 text-sm"))
    .children(
      h.span.class(cn("truncate text-muted-foreground")).children(prompt.model),
      h.span.class(cn("shrink-0 font-semibold tabular-nums")).children(`${prompt.tokens} tokens`),
    ),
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
  ...prompt.messages.map((shown) => Shown(h, shown, total)),
];

/** The right column while inspecting: the prompt the next reply would be sent, message by message. */
export const PromptPanel = (
  h: Html.H<ChatPageMessage>,
  prompt: AsyncResult.AsyncResult<Reply_Prompt, string>,
  total: number,
) =>
  h.aside
    .class(
      cn(
        glass,
        "fixed inset-2 z-20 flex flex-col overflow-hidden max-md:bg-background md:static md:inset-auto md:w-[26rem] md:shrink-0",
      ),
    )
    .attr("aria-label", "Prompt")
    .children(
      h.header
        .class(cn("flex h-14 shrink-0 items-center gap-2 border-b border-border px-4"))
        .children(
          h.h2.class(cn("font-serif text-lg")).children("Next prompt"),
          h.span.class(cn("text-xs text-muted-foreground")).children("with your draft, not sent"),
          h.button
            .class(
              cn(
                "ml-auto flex size-8 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
              ),
            )
            .attrs({ type: "button", "aria-label": "Close prompt" })
            .on("click", ChatPageMessage.ClickedInspect())
            .children(Icon(h, X, "size-4")),
        ),
      h.div
        .class(cn("flex flex-1 flex-col gap-2 overflow-y-auto p-4"))
        .children(
          ...(AsyncResult.isFailure(prompt)
            ? [
                h.p
                  .class(cn("text-sm text-destructive"))
                  .attr("role", "alert")
                  .children("The prompt could not be built."),
              ]
            : AsyncResult.isSuccess(prompt)
              ? Body(h, prompt.value, total)
              : [h.p.class(cn("text-sm text-muted-foreground")).children("Building…")]),
        ),
    );
