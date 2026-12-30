import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { ExternalLink } from "lucide";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { input } from "../../components/ui/Panel.ts";
import { byOwner, Owner } from "../../queries/chats/Owner.ts";
import { ChatsTag, WorldsTag } from "../../queries/tags.ts";
import { ListWorlds } from "../../queries/worlds/ListWorlds.ts";
import { AppRoute } from "../../routes.ts";

const ChatWorldMessage = UiSchema.TaggedEnum({
  PickedWorld: { name: Schema.String },
  SucceededLink: {},
  FailedLink: { reason: Schema.String },
});

class LinkChatWorld extends Command.Service<LinkChatWorld>()("worlds/LinkChatWorld", {
  args: { owner: Owner, chat: Schema.String, name: Schema.NullOr(Schema.String) },
  success: ChatWorldMessage,
  invalidates: () => [ChatsTag, WorldsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ owner, chat, name }) =>
        withReason(
          byOwner<Effect.Effect<void, unknown>>(owner, {
            card: (card) => taverne.linkChatWorld(card, chat, { payload: { name } }),
            group: (group) => taverne.linkGroupChatWorld(group, chat, { payload: { name } }),
          }),
        ).pipe(
          Effect.match({
            onSuccess: () => ChatWorldMessage.SucceededLink(),
            onFailure: (reason) => ChatWorldMessage.FailedLink({ reason }),
          }),
        );
    }),
  );
}

const ChatWorldDef = Html.component({
  name: "ChatWorldPicker",
  props: Schema.Struct({
    owner: Owner,
    chat: Schema.String,
    current: Schema.String,
  }),
  model: Schema.Struct({ error: Schema.String }),
  message: ChatWorldMessage,
  queries: {
    worlds: { query: ListWorlds, args: () => ({}) },
  },
});

/** Reads the chat-bound lorebook name (`chat_metadata.world_info`) from a chat header. */
export const chatWorldOf = (header: unknown): string => {
  if (typeof header !== "object" || header === null || Array.isArray(header)) return "";
  const metadata = (header as { readonly chat_metadata?: unknown }).chat_metadata;
  if (typeof metadata !== "object" || metadata === null || Array.isArray(metadata)) return "";
  const world = (metadata as { readonly world_info?: unknown }).world_info;
  return typeof world === "string" ? world : "";
};

const optionsOf = (names: ReadonlyArray<string> | undefined, current: string) => [
  { value: "", label: "None" },
  ...(current !== "" && !(names ?? []).includes(current)
    ? [{ value: current, label: names === undefined ? current : `${current} (missing)` }]
    : []),
  ...(names ?? []).map((name) => ({ value: name, label: name })),
];

const ChatWorldPickerNoDeps = ChatWorldDef.make({
  init: () => ({ error: "" }),
  update: {
    PickedWorld: ($, { name }) =>
      $.evolve({ error: "" }).run(
        LinkChatWorld.make({
          owner: $.props.owner,
          chat: $.props.chat,
          name: name === "" ? null : name,
        }),
      ),
    SucceededLink: ($) => $.evolve({ error: "" }),
    FailedLink: ($, { reason }) => $.evolve({ error: reason }),
  },
  view: (h, model) => {
    const names = AsyncResult.getOrElse(h.queries.worlds, () => undefined)?.names;
    const current = h.props.current;
    return h.div.class(cn("flex flex-col gap-1.5")).children(
      h.div.class(cn("flex items-center justify-between gap-2")).children(
        h.span.class(cn("text-sm text-muted-foreground")).children("Chat lorebook"),
        current !== "" &&
          h.a
            .class(
              cn(
                "inline-flex items-center gap-1 text-xs text-primary transition-colors hover:underline",
              ),
            )
            .attr("href", AppRoute.print(AppRoute.Worlds({ search: { name: current } })))
            .children("Open", Icon(h, ExternalLink, "size-3")),
      ),
      h.select
        .class(cn(input, "h-8 px-2 text-xs"))
        .attr("aria-label", "Chat lorebook")
        .value(current)
        .on("change", ({ value }) => ChatWorldMessage.PickedWorld({ name: value }))
        .children(
          ...optionsOf(names, current).map((option) =>
            h.option.attr("value", option.value).children(option.label),
          ),
        ),
      model.error !== "" &&
        h.p.class(cn("text-xs text-destructive")).attr("role", "alert").children(model.error),
    );
  },
});

/** Picker to bind or unbind a lorebook for one character or group chat. */
export const ChatWorldPicker = ChatWorldPickerNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ListWorlds.layer, LinkChatWorld.layer).pipe(Layer.provide(Taverne.layer())),
  ),
);
