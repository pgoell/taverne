import type { Html } from "@effect/ui/html";
import {
  Bookmark,
  Check,
  ChevronDown,
  CornerLeftUp,
  GitBranch,
  MessagesSquare,
  Pencil,
  Plus,
  Trash2,
  X,
} from "lucide";
import type { Chats_Found, Chats_Summary } from "../../../../../api/generated.ts";
import { ago } from "../../../../../components/ago/ago.ts";
import { cn } from "../../../../../components/ui/cn.ts";
import { Icon } from "../../../../../components/ui/Icon.ts";
import { Snippet } from "../../../../home/Snippet.ts";
import { excerpt } from "../../../../search/SearchPage.ts";
import { ChatPageMessage } from "../../../actions.ts";
import { FocusAtEnd } from "../../../messages/controls/Controls.ts";
import { type ChatFork, headerChatLabel, parseChatName, previewText } from "./format.ts";

/** Compact chat trigger button in the chat header, plus parent jump when viewing a fork. */
export const ChatSwitcher = (
  h: Html.H<ChatPageMessage>,
  options: {
    readonly ownerName: string;
    readonly chat: string | undefined;
    readonly chats: ReadonlyArray<Chats_Summary>;
    readonly parentChat: string | undefined;
    readonly open: boolean;
  },
) =>
  h.div.class(cn("flex min-w-0 flex-1 items-center gap-1 sm:flex-none")).children(
    h.button
      .class(
        cn(
          "flex min-w-0 flex-1 flex-col items-start justify-center rounded-lg px-1.5 py-1 text-left text-foreground transition-colors hover:bg-accent/70 sm:h-8 sm:max-w-48 sm:flex-none sm:flex-row sm:items-center sm:gap-1.5 sm:rounded-md sm:border sm:border-border sm:bg-input/70 sm:px-2.5 sm:py-0 sm:text-xs sm:hover:bg-accent",
          options.open && "bg-accent text-foreground sm:border-primary/40",
        ),
      )
      .attrs({
        type: "button",
        "aria-label": "Chats",
        "aria-expanded": options.open ? "true" : "false",
        title:
          options.chat === undefined
            ? "Browse chats"
            : `${options.chat} - Click to switch or manage chats`,
      })
      .on("click", ChatPageMessage.ClickedHistory())
      .children(
        h.span
          .class(cn("w-full truncate text-[15px] leading-tight font-semibold sm:hidden"))
          .children(options.ownerName),
        h.span
          .class(
            cn("flex w-full min-w-0 items-center gap-1 text-xs text-muted-foreground sm:contents"),
          )
          .children(
            Icon(h, MessagesSquare, "hidden size-3.5 shrink-0 text-muted-foreground sm:block"),
            h.span
              .class(cn("min-w-0 truncate sm:flex-1 sm:max-w-32 sm:font-medium sm:text-foreground"))
              .children(headerChatLabel(options.chat, options.ownerName)),
            options.chats.length > 1 &&
              h.span
                .class(
                  cn(
                    "shrink-0 rounded-full bg-muted px-1.5 py-px text-[10.5px] text-muted-foreground tabular-nums sm:text-[11px]",
                  ),
                )
                .children(String(options.chats.length)),
            Icon(
              h,
              ChevronDown,
              cn(
                "size-3.5 shrink-0 text-muted-foreground transition-transform",
                options.open && "rotate-180",
              ),
            ),
          ),
      ),
    options.parentChat !== undefined &&
      options.chats.some((one) => one.name === options.parentChat) &&
      h.button
        .class(
          cn(
            "flex shrink-0 items-center gap-1.5 rounded-md px-2 py-1 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground max-sm:hidden",
          ),
        )
        .attrs({
          type: "button",
          "aria-label": `Back to ${options.parentChat}`,
          title: `Parent chat: ${options.parentChat}`,
        })
        .on("click", ChatPageMessage.PickedChat({ chat: options.parentChat }))
        .children(Icon(h, CornerLeftUp, "size-3.5")),
  );

const ForkBadge = <M>(h: Html.H<M>, fork: ChatFork) =>
  h.span
    .class(
      cn(
        "inline-flex shrink-0 items-center gap-1 rounded-full bg-muted px-1.5 py-px text-[10px] font-medium text-muted-foreground",
      ),
    )
    .children(
      Icon(h, fork.kind === "Checkpoint" ? Bookmark : GitBranch, "size-2.5"),
      `${fork.kind} #${fork.number}`,
    );

/** Inline form to rename one chat row without leaving the history panel. */
export const RenameRow = <M>(
  h: Html.H<M>,
  options: {
    readonly value: string;
    readonly saving: boolean;
    readonly onInput: (text: string) => M;
    readonly onSubmit: M;
    readonly onCancel: M;
  },
) =>
  h.form
    .class(cn("flex items-center gap-1.5 rounded-lg border border-primary/50 bg-input p-2"))
    .on("submit", options.onSubmit)
    .children(
      h.input
        .class(
          cn(
            "h-9 min-w-0 flex-1 bg-transparent px-1.5 text-base text-foreground outline-none sm:h-8 sm:text-sm",
          ),
        )
        .attrs({ "aria-label": "Chat name", placeholder: "Chat name" })
        .disabled(options.saving)
        .onMount(FocusAtEnd({}))
        .value(options.value)
        .on("input", ({ value }) => options.onInput(value))
        .on("keydown", ({ key }) => (key === "Escape" ? options.onCancel : undefined)),
      h.button
        .class(
          cn(
            "flex size-8 shrink-0 items-center justify-center rounded-md bg-primary text-primary-foreground transition-colors hover:bg-primary/90 disabled:opacity-40",
          ),
        )
        .attrs({ type: "submit", "aria-label": "Save name", title: "Save name" })
        .disabled(options.saving || options.value.trim() === "")
        .children(Icon(h, Check, "size-3.5")),
      h.button
        .class(
          cn(
            "flex size-8 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
          ),
        )
        .attrs({ type: "button", "aria-label": "Cancel rename", title: "Cancel" })
        .on("click", options.onCancel)
        .children(Icon(h, X, "size-3.5")),
    );

/** Inline confirmation strip shown before deleting a chat from the list. */
export const DeleteConfirmRow = <M>(
  h: Html.H<M>,
  options: {
    readonly title: string;
    readonly deleting: boolean;
    readonly onConfirm: M;
    readonly onCancel: M;
  },
) =>
  h.div
    .class(
      cn(
        "flex flex-col gap-2 rounded-lg border border-destructive/40 bg-destructive/10 px-3 py-2.5",
      ),
    )
    .children(
      h.p
        .class(cn("text-xs text-foreground"))
        .children(
          "Delete ",
          h.span.class(cn("font-semibold")).children(options.title),
          "? This cannot be undone.",
        ),
      h.div.class(cn("flex items-center justify-end gap-1.5")).children(
        h.button
          .class(
            cn(
              "inline-flex h-9 items-center rounded-md px-3 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:h-7 sm:px-2.5",
            ),
          )
          .attr("type", "button")
          .disabled(options.deleting)
          .on("click", options.onCancel)
          .children("Keep"),
        h.button
          .class(
            cn(
              "inline-flex h-9 items-center gap-1 rounded-md bg-destructive px-3 text-xs font-semibold text-foreground transition-opacity hover:opacity-90 disabled:opacity-40 sm:h-7 sm:px-2.5",
            ),
          )
          .attrs({ type: "button", "aria-label": "Confirm delete" })
          .disabled(options.deleting)
          .on("click", options.onConfirm)
          .children(Icon(h, Trash2, "size-3"), options.deleting ? "Deleting…" : "Delete"),
      ),
    );

/** One rich chat history card with clean title, last-message snippet, metadata, and row actions. */
export const ChatCard = <M>(
  h: Html.H<M>,
  options: {
    readonly chat: Chats_Summary;
    readonly ownerName: string;
    readonly active: boolean;
    readonly disabled: boolean;
    readonly onPick: M;
    readonly onRename: M;
    readonly onDelete: M;
  },
) => {
  const { chat, active } = options;
  const parsed = parseChatName(chat.name, options.ownerName);
  const preview = previewText(chat.last_message);
  const time = ago(chat.last_date);
  const count = `${chat.messages} ${chat.messages === 1 ? "msg" : "msgs"}`;
  return h.div
    .class(
      cn(
        "group/row relative rounded-lg border transition-colors",
        active
          ? "border-primary/50 bg-primary/10"
          : "border-border bg-black/15 hover:border-border hover:bg-accent/60",
      ),
    )
    .children(
      h.button
        .class(cn("flex w-full flex-col gap-1.5 px-3 py-2.5 text-left"))
        .attrs({
          type: "button",
          title: chat.name,
          ...(active ? { "aria-current": "true" } : {}),
        })
        .on("click", options.onPick)
        .children(
          h.div
            .class(cn("flex w-full items-center gap-1.5"))
            .children(
              active &&
                h.span
                  .class(cn("size-1.5 shrink-0 rounded-full bg-primary"))
                  .attr("aria-hidden", "true"),
              h.span
                .class(
                  cn(
                    "min-w-0 truncate text-sm font-medium",
                    active ? "text-foreground" : "text-foreground/90",
                  ),
                )
                .children(parsed.title),
              parsed.fork !== null && ForkBadge(h, parsed.fork),
              time !== "" &&
                h.span
                  .class(cn("ml-auto shrink-0 text-[11px] text-muted-foreground tabular-nums"))
                  .children(time),
            ),
          preview === ""
            ? h.p.class(cn("text-xs italic text-muted-foreground/70")).children("No messages yet")
            : h.p
                .class(cn("line-clamp-2 text-xs leading-relaxed text-muted-foreground"))
                .children(...Snippet(h, preview)),
          h.div
            .class(
              cn(
                "flex w-full items-center gap-2 pr-22 text-[11px] text-muted-foreground/80 sm:pr-14",
              ),
            )
            .children(
              h.span.class(cn("tabular-nums")).children(`${count} · ${chat.size}`),
              active &&
                h.span
                  .class(cn("rounded-full bg-primary/15 px-1.5 py-px text-[10px] text-primary"))
                  .children("Open"),
            ),
        ),
      h.div
        .class(
          cn(
            "absolute right-1.5 bottom-1 flex items-center gap-1 transition-opacity sm:right-2 sm:bottom-1.5 sm:gap-0.5",
            "pointer-fine:opacity-0 pointer-fine:group-hover/row:opacity-100 pointer-fine:group-focus-within/row:opacity-100",
          ),
        )
        .children(
          h.button
            .class(
              cn(
                "flex size-9 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:opacity-40 sm:size-7",
              ),
            )
            .attrs({ type: "button", "aria-label": `Rename ${parsed.title}`, title: "Rename" })
            .disabled(options.disabled)
            .on("click", options.onRename)
            .children(Icon(h, Pencil, "size-3.5")),
          h.button
            .class(
              cn(
                "flex size-9 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-destructive/15 hover:text-destructive disabled:opacity-40 sm:size-7",
              ),
            )
            .attrs({ type: "button", "aria-label": `Delete ${parsed.title}`, title: "Delete" })
            .disabled(options.disabled)
            .on("click", options.onDelete)
            .children(Icon(h, Trash2, "size-3.5")),
        ),
    );
};

/** One full-text message match across the character's chats, jumping directly to that message. */
export const MessageMatchRow = <M>(
  h: Html.H<M>,
  options: {
    readonly hit: Chats_Found;
    readonly ownerName: string;
    readonly term: string;
    readonly onPick: M;
  },
) => {
  const parsed = parseChatName(options.hit.chat, options.ownerName);
  const [before, matched, after] = excerpt(options.hit.text, options.term);
  return h.button
    .class(
      cn(
        "flex w-full flex-col gap-1 rounded-lg border border-border bg-black/15 px-3 py-2 text-left transition-colors hover:bg-accent",
      ),
    )
    .attrs({ type: "button", title: `${options.hit.chat} - message #${options.hit.message}` })
    .on("click", options.onPick)
    .children(
      h.div
        .class(cn("flex w-full items-center gap-1.5 text-[11px] text-muted-foreground"))
        .children(
          h.span
            .class(cn("min-w-0 truncate font-medium text-foreground/85"))
            .children(parsed.title),
          parsed.fork !== null && ForkBadge(h, parsed.fork),
          h.span
            .class(cn("ml-auto shrink-0 font-mono tabular-nums"))
            .children(`#${options.hit.message}`),
        ),
      h.p
        .class(cn("line-clamp-2 text-xs leading-relaxed text-muted-foreground"))
        .children(
          before,
          h.mark.class(cn("rounded-sm bg-primary/30 text-foreground")).children(matched),
          after,
        ),
    );
};

/** Expandable inline drawer for creating a named chat or choosing an alternate greeting. */
export const NewChatDrawer = <M>(
  h: Html.H<M>,
  options: {
    readonly name: string;
    readonly greeting: number;
    readonly greetings: ReadonlyArray<string>;
    readonly creating: boolean;
    readonly onName: (text: string) => M;
    readonly onGreeting: (index: number) => M;
    readonly onSubmit: M;
    readonly onCancel: M;
  },
) =>
  h.form
    .class(cn("flex flex-col gap-2.5 border-b border-border bg-black/20 px-3.5 py-3"))
    .on("submit", options.onSubmit)
    .children(
      h.div
        .class(cn("flex items-center justify-between gap-2"))
        .children(
          h.span
            .class(cn("text-xs font-semibold tracking-wide text-muted-foreground uppercase"))
            .children("New chat options"),
          h.button
            .class(
              cn(
                "rounded-md px-2 py-1 text-xs text-muted-foreground hover:bg-accent hover:text-foreground",
              ),
            )
            .attr("type", "button")
            .on("click", options.onCancel)
            .children("Cancel"),
        ),
      h.input
        .class(
          cn(
            "h-10 w-full rounded-md border border-border bg-input px-2.5 text-base text-foreground outline-none placeholder:text-muted-foreground/70 focus:border-primary/50 sm:h-8 sm:text-xs",
          ),
        )
        .attrs({
          type: "text",
          "aria-label": "New chat name",
          placeholder: "Chat name (optional, defaults to timestamp)",
        })
        .value(options.name)
        .on("input", ({ value }) => options.onName(value))
        .on("keydown", ({ key }) => (key === "Escape" ? options.onCancel : undefined)),
      options.greetings.length > 1 &&
        h.div.class(cn("flex flex-col gap-1.5")).children(
          h.span
            .class(cn("text-[11px] font-medium text-muted-foreground"))
            .children(`Opening greeting (${options.greetings.length} available)`),
          h.div.class(cn("flex max-h-40 flex-col gap-1.5 overflow-y-auto pr-0.5")).children(
            ...options.greetings.map((text, index) => {
              const picked = options.greeting === index;
              return h.button
                .class(
                  cn(
                    "flex flex-col gap-0.5 rounded-md border px-2.5 py-2 text-left transition-colors",
                    picked
                      ? "border-primary/60 bg-primary/15"
                      : "border-border bg-input/60 hover:bg-accent",
                  ),
                )
                .attrs({ type: "button", "aria-pressed": picked ? "true" : "false" })
                .on("click", options.onGreeting(index))
                .children(
                  h.span
                    .class(
                      cn(
                        "text-[11px] font-semibold",
                        picked ? "text-primary" : "text-foreground/85",
                      ),
                    )
                    .children(index === 0 ? "Greeting #1 (Default)" : `Alternate #${index}`),
                  h.span
                    .class(cn("line-clamp-2 text-xs leading-snug text-muted-foreground"))
                    .children(...Snippet(h, previewText(text))),
                );
            }),
          ),
        ),
      h.button
        .class(
          cn(
            "inline-flex h-8 w-full items-center justify-center gap-1.5 rounded-md bg-primary px-3 text-xs font-semibold text-primary-foreground transition-colors hover:bg-primary/90 disabled:opacity-40",
          ),
        )
        .attr("type", "submit")
        .disabled(options.creating)
        .children(Icon(h, Plus, "size-3.5"), options.creating ? "Creating…" : "Start chat"),
    );
