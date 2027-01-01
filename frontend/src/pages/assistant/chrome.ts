import type { Html } from "@effect/ui/html";
import { ArrowLeft, ArrowUp, Plus, Square, WandSparkles, X } from "lucide";
import { cn } from "../../components/ui/cn.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { input, quietButton } from "../../components/ui/Panel.ts";
import { AppRoute, chatUrl, groupChatUrl } from "../../routes.ts";
import { touchFirst } from "../chat/page/ComposerBox.ts";
import { AssistantMessage } from "./actions.ts";
import type { ScopeProps } from "./conversation.ts";

type H = Html.H<AssistantMessage>;

const suggestions = (
  name: string | null,
  groupName: string | null,
  chat: string | null,
  world: string | null,
): ReadonlyArray<string> => {
  if (groupName !== null && chat !== null) {
    return [
      `Read this group chat for ${groupName} and propose lorebook entries for recurring locations or NPCs.`,
      `Review recent messages in ${groupName} and suggest formatting regex scripts if needed.`,
      `Summarize key events in this chat and update the characters' scenarios to match.`,
    ];
  }
  if (name !== null && chat !== null) {
    return [
      `Read this chat with ${name} and propose lorebook entries for new NPCs or places we introduced.`,
      `Update ${name}'s scenario or description to reflect what happened in this chat.`,
      `Give ${name} two more alternate greetings that open in different places.`,
    ];
  }
  if (world !== null) {
    return [
      `Review the lorebook "${world}" and tighten overlapping keywords.`,
      `Add a new entry to "${world}" for a recurring location or faction.`,
      `Trim verbose entries in "${world}" to save context tokens while keeping every fact.`,
    ];
  }
  if (name !== null) {
    return [
      `Give ${name} two more alternate greetings that open in different places.`,
      `Tighten ${name}'s description and keep every fact.`,
      `Write example dialogue that shows how ${name} talks.`,
    ];
  }
  return [
    "Create a new character: a retired starship pilot who runs a noodle bar on a space station.",
    "Add a lorebook entry for the station's noodle bar, keyed on noodles and bar.",
    "Read my prompts and lower the temperature if it is above 1.",
    "Make a regex script that removes asterisks from replies.",
  ];
};

const emptyHeading = (
  name: string | null,
  groupName: string | null,
  chat: string | null,
  world: string | null,
) => {
  if (groupName !== null && chat !== null) return `Work on ${groupName} and this chat`;
  if (groupName !== null) return `Work on ${groupName}`;
  if (name !== null && chat !== null) return `Work on ${name} and this chat`;
  if (world !== null) return `What should change in ${world}?`;
  if (name !== null) return `What should change about ${name}?`;
  return "What should we make?";
};

/** Empty state shown before a scoped or general conversation has any turns. */
export const Empty = (
  h: H,
  name: string | null,
  groupName: string | null,
  chat: string | null,
  world: string | null,
  ready: boolean,
) =>
  h.div
    .class(cn("m-auto flex w-full max-w-xl flex-col items-center gap-4 px-2 py-8 text-center"))
    .children(
      h.span
        .class(
          cn("flex size-12 items-center justify-center rounded-full bg-primary/15 text-primary"),
        )
        .children(Icon(h, WandSparkles, "size-6")),
      h.h2
        .class(cn("max-w-full break-words font-serif text-xl"))
        .children(emptyHeading(name, groupName, chat, world)),
      h.p
        .class(cn("text-sm text-muted-foreground"))
        .children(
          "The assistant uses your chat connection. It reads your characters, chats, groups, lorebooks, prompts, regex scripts, quick replies and personas, and every change waits for you to apply it.",
        ),
      h.div
        .class(cn("flex w-full flex-col gap-2"))
        .children(
          ...suggestions(name, groupName, chat, world).map((text) =>
            h.button
              .class(
                cn(
                  "rounded-lg border border-border bg-black/15 px-3 py-2.5 text-left text-sm break-words transition-colors hover:bg-accent",
                ),
              )
              .attr("type", "button")
              .disabled(!ready)
              .on("click", AssistantMessage.ClickedSuggestion({ text }))
              .children(text),
          ),
        ),
    );

const roundButton =
  "flex size-11 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground transition-colors hover:bg-primary/90 disabled:opacity-40";

/** Bottom message composer with Enter-to-send and Stop control while streaming. */
export const Composer = (h: H, draft: string, asking: boolean, ready: boolean) =>
  h.form
    .class(
      cn(
        "flex shrink-0 items-end gap-2 border-t border-border p-2 sm:p-3 sm:px-[max(0.75rem,calc((100%-48rem)/2))]",
      ),
    )
    .on("submit", AssistantMessage.RequestedSend(), { preventDefault: true })
    .children(
      h.textarea
        .class(cn(input, "h-auto max-h-48 min-h-11 resize-none py-2.5 leading-6"))
        .attrs({
          "aria-label": "Ask the assistant",
          placeholder: "Ask for something new, or a change…",
          rows: String(Math.min(6, Math.max(1, draft.split("\n").length))),
        })
        .value(draft)
        .on("input", ({ value }) => AssistantMessage.UpdatedDraft({ text: value }))
        .on(
          "keydown",
          ({ key, shift, composing }) =>
            key === "Enter" && !shift && !composing && !touchFirst()
              ? AssistantMessage.RequestedSend()
              : undefined,
          { preventDefault: true },
        ),
      asking
        ? h.button
            .class(cn(roundButton))
            .attrs({ type: "button", "aria-label": "Stop" })
            .on("click", AssistantMessage.ClickedStop())
            .children(Icon(h, Square, "size-4 fill-current"))
        : h.button
            .class(cn(roundButton))
            .attrs({ type: "submit", "aria-label": "Send" })
            .disabled(!ready || draft.trim() === "")
            .children(Icon(h, ArrowUp, "size-5")),
    );

const backHrefOf = (scope: ScopeProps): string | undefined => {
  if (scope.card !== null && scope.chat !== null) return chatUrl(scope.card, scope.chat);
  if (scope.group !== null && scope.chat !== null) return groupChatUrl(scope.group, scope.chat);
  if (scope.card !== null)
    return AppRoute.print(AppRoute.Character({ params: { card: scope.card } }));
  if (scope.group !== null)
    return AppRoute.print(AppRoute.Group({ params: { group: scope.group } }));
  if (scope.world !== null)
    return AppRoute.print(AppRoute.Worlds({ search: { name: scope.world } }));
  return undefined;
};

const scopeLabelOf = (
  name: string | null,
  groupName: string | null,
  chat: string | null,
  world: string | null,
): string | null => {
  const parts: Array<string> = [];
  if (name !== null) parts.push(name);
  if (groupName !== null) parts.push(groupName);
  if (chat !== null) parts.push(chat);
  if (world !== null) parts.push(world);
  return parts.length === 0 ? null : parts.join(" - ");
};

const ScopeBadge = (h: H, label: string | null, backHref: string | undefined) =>
  label !== null &&
  h.div
    .class(
      cn(
        "flex min-w-0 items-center gap-1 rounded-full border border-border bg-black/25 py-0.5 pr-1 pl-2 text-xs text-muted-foreground",
      ),
    )
    .children(
      backHref !== undefined
        ? h.a
            .class(cn("inline-flex min-w-0 items-center gap-1 truncate hover:text-foreground"))
            .attrs({ href: backHref, title: `Back to ${label}` })
            .children(
              Icon(h, ArrowLeft, "size-3 shrink-0"),
              h.span.class(cn("truncate")).children(label),
            )
        : h.span.class(cn("truncate")).children(label),
      h.button
        .class(
          cn(
            "flex size-7 shrink-0 items-center justify-center rounded-full text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-5",
          ),
        )
        .attrs({
          type: "button",
          "aria-label": "Clear scope",
          title: "Switch to general assistant",
        })
        .on("click", AssistantMessage.ClearedScope())
        .children(Icon(h, X, "size-3.5 sm:size-3")),
    );

const ModelPicker = (
  h: H,
  selected: string | null,
  defaultModel: string | null,
  models: ReadonlyArray<{ readonly id: string; readonly name: string }>,
  disabled: boolean,
  className?: string,
) =>
  models.length > 0 &&
  h.select
    .class(
      cn(
        input,
        "h-9 w-full px-2 text-base text-muted-foreground sm:h-8 sm:w-auto sm:max-w-48 sm:text-xs",
        className,
      ),
    )
    .attrs({ "aria-label": "Assistant model", title: "Model for assistant answers" })
    .disabled(disabled)
    .value(selected ?? "")
    .on("change", ({ value }) =>
      AssistantMessage.PickedModel({ model: value === "" ? null : value }),
    )
    .children(
      h.option
        .attr("value", "")
        .children(defaultModel ? `Chat model (${defaultModel})` : "Chat model"),
      ...models.map((item) => h.option.attr("value", item.id).children(item.name || item.id)),
    );

/** Top header with interactive scope pill, model picker, and New button. */
export const AssistantHeader = (
  h: H,
  options: {
    readonly scope: ScopeProps;
    readonly name: string | null;
    readonly groupName: string | null;
    readonly modelOverride: string | null;
    readonly defaultModel: string | null;
    readonly models: ReadonlyArray<{ readonly id: string; readonly name: string }>;
    readonly hasTurns: boolean;
    readonly asking: boolean;
  },
) => {
  const scopeLabel = scopeLabelOf(
    options.name,
    options.groupName,
    options.scope.chat,
    options.scope.world,
  );
  return h.div.class(cn("flex shrink-0 flex-col border-b border-border")).children(
    h.header.class(cn("flex h-14 items-center gap-2 px-3 sm:px-5")).children(
      Icon(h, WandSparkles, "size-5 shrink-0 text-primary"),
      h.h1.class(cn("shrink-0 font-serif text-lg")).children("Assistant"),
      ScopeBadge(h, scopeLabel, backHrefOf(options.scope)),
      h.span.class(cn("flex-1")),
      ModelPicker(
        h,
        options.modelOverride,
        options.defaultModel,
        options.models,
        options.asking,
        "hidden sm:inline-block",
      ),
      options.hasTurns &&
        h.button
          .class(quietButton)
          .attrs({ type: "button", "aria-label": "New conversation", title: "New conversation" })
          .disabled(options.asking)
          .on("click", AssistantMessage.ClickedNewConversation())
          .children(Icon(h, Plus, "size-4"), h.span.class(cn("hidden sm:inline")).children("New")),
    ),
    options.models.length > 0 &&
      h.div
        .class(cn("border-t border-border/60 px-3 py-1.5 sm:hidden"))
        .children(
          ModelPicker(
            h,
            options.modelOverride,
            options.defaultModel,
            options.models,
            options.asking,
          ),
        ),
  );
};
