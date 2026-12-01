import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { Note, Panel } from "../../components/ui/Panel.ts";
import { MediaChoice, ReadExternalMedia } from "../../queries/settings/media/ReadExternalMedia.ts";
import { MessageLook, ReadMessageLook } from "../../queries/settings/media/ReadMessageLook.ts";
import { SettingsTag } from "../../queries/tags.ts";

const MediaMessage = UiSchema.TaggedEnum({
  ToggledExternalMedia: { forbid: Schema.Boolean },
  SettledCard: { card: Schema.String, choice: MediaChoice },
  ChoseLook: { look: MessageLook },
  SucceededSave: {},
  FailedSave: { reason: Schema.String },
});
type MediaMessage = typeof MediaMessage.Type;

class SwitchExternalMedia extends Command.Service<SwitchExternalMedia>()(
  "settings/SwitchExternalMedia",
  {
    args: { forbid: Schema.Boolean },
    success: MediaMessage,
    invalidates: () => [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ forbid }) =>
        withReason(taverne.switchExternalMedia({ payload: { forbid } })).pipe(
          Effect.match({
            onSuccess: () => MediaMessage.SucceededSave(),
            onFailure: (reason) => MediaMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

class SettleExternalMedia extends Command.Service<SettleExternalMedia>()(
  "settings/SettleExternalMedia",
  {
    args: { card: Schema.String, choice: MediaChoice },
    success: MediaMessage,
    invalidates: () => [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, choice }) =>
        withReason(taverne.settleExternalMedia(card, { payload: { choice } })).pipe(
          Effect.match({
            onSuccess: () => MediaMessage.SucceededSave(),
            onFailure: (reason) => MediaMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

class ChangeMessageLook extends Command.Service<ChangeMessageLook>()("settings/ChangeMessageLook", {
  args: { look: MessageLook },
  success: MediaMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ look }) =>
        withReason(taverne.changeMessageLook({ payload: { look } })).pipe(
          Effect.match({
            onSuccess: () => MediaMessage.SucceededSave(),
            onFailure: (reason) => MediaMessage.FailedSave({ reason }),
          }),
        );
    }),
  );
}

const MediaModel = Schema.Struct({ error: Schema.String });

const MediaDef = Html.component({
  name: "Media",
  model: MediaModel,
  message: MediaMessage,
  queries: {
    external: { query: ReadExternalMedia, args: () => ({}) },
    look: { query: ReadMessageLook, args: () => ({}) },
  },
});

type H = Html.H<MediaMessage>;

const Switch = (h: H, on: boolean, label: string, message: MediaMessage) =>
  h.button
    .class(
      cn(
        "relative h-6 w-10 shrink-0 rounded-full border border-border bg-input transition-colors",
        on && "border-primary/60 bg-primary/70",
      ),
    )
    .attrs({
      type: "button",
      role: "switch",
      "aria-checked": on ? "true" : "false",
      "aria-label": label,
    })
    .on("click", message)
    .children(
      h.span.class(
        cn(
          "absolute top-0.5 left-0.5 size-4.5 rounded-full bg-foreground/80 transition-transform",
          on && "translate-x-4 bg-primary-foreground",
        ),
      ),
    );

/** One card that settles external media for itself, with the way back to the switch. */
const CardRow = (h: H, card: string, choice: "allowed" | "forbidden") =>
  h.div
    .class(cn("flex items-center gap-3 rounded-lg px-2 py-1.5 text-sm hover:bg-accent/50"))
    .children(
      h.span.class(cn("min-w-0 flex-1 truncate")).children(card),
      h.span
        .class(
          cn(
            "rounded-full px-2 py-0.5 text-[11px]",
            choice === "allowed"
              ? "bg-primary/20 text-foreground"
              : "bg-muted text-muted-foreground",
          ),
        )
        .children(choice === "allowed" ? "always loads" : "never loads"),
      h.button
        .class(
          cn(
            "shrink-0 rounded-md px-2 py-1 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
          ),
        )
        .attrs({ type: "button", "aria-label": `Follow the switch for ${card}` })
        .on("click", MediaMessage.SettledCard({ card, choice: "global" }))
        .children("Follow the switch"),
    );

const view = MediaDef.fragment((h, model: typeof MediaModel.Type) => {
  const external = AsyncResult.getOrElse(h.queries.external, () => undefined);
  const forbid = external?.forbid ?? true;
  const settled = [
    ...(external?.allowed ?? []).map((card) => ({ card, choice: "allowed" as const })),
    ...(external?.forbidden ?? []).map((card) => ({ card, choice: "forbidden" as const })),
  ];
  const written =
    AsyncResult.getOrElse(h.queries.look, () => ({ look: "theme" as const })).look === "written";
  return h.div
    .class(cn("flex flex-col gap-4"))
    .children(
      Panel(
        h,
        "Phones and screens in replies",
        "Some cards and presets have the model draw a phone, a text thread or a call in HTML.",
      ).children(
        h.div
          .class(cn("flex items-center gap-4"))
          .children(
            Switch(
              h,
              written,
              "Show them as written",
              MediaMessage.ChoseLook({ look: written ? "theme" : "written" }),
            ),
            h.div.children(
              h.div.class(cn("text-sm font-medium")).children("Show them as written"),
              h.p
                .class(cn("text-sm text-muted-foreground"))
                .children(
                  written
                    ? "Each reply keeps the colours and fonts it chose, as in SillyTavern."
                    : "Their colours and fonts follow Taverne's theme. The layout stays as the reply drew it.",
                ),
            ),
          ),
      ),
      Panel(
        h,
        "External media",
        "Messages can name pictures, sound and video on other sites. Loading one tells that site you are reading the message.",
      ).children(
        h.div
          .class(cn("flex items-center gap-4"))
          .children(
            Switch(
              h,
              forbid,
              "Block external media",
              MediaMessage.ToggledExternalMedia({ forbid: !forbid }),
            ),
            h.div.children(
              h.div.class(cn("text-sm font-medium")).children("Block external media"),
              h.p
                .class(cn("text-sm text-muted-foreground"))
                .children(
                  forbid
                    ? "Only pictures, sound and video from taverne itself load. A chat shows a note where the rest was."
                    : "Every message loads whatever it names, from any site.",
                ),
            ),
          ),
        Note(h, model.error, "error"),
      ),
      settled.length > 0 &&
        Panel(
          h,
          "Characters that settle it themselves",
          "These chats keep their own answer, whichever way the switch is thrown.",
        ).children(
          h.div
            .class(cn("-mx-2 flex flex-col gap-0.5"))
            .children(...settled.map(({ card, choice }) => CardRow(h, card, choice))),
        ),
    );
});

const MediaNoDepsInner = MediaDef.make({
  init: () => ({ error: "" }),
  update: {
    ToggledExternalMedia: ($, { forbid }) =>
      $.evolve({ error: "" }).run(SwitchExternalMedia.make({ forbid })),
    SettledCard: ($, { card, choice }) =>
      $.evolve({ error: "" }).run(SettleExternalMedia.make({ card, choice })),
    ChoseLook: ($, { look }) => $.evolve({ error: "" }).run(ChangeMessageLook.make({ look })),
    SucceededSave: ($) => $.evolve({ error: "" }),
    FailedSave: ($, { reason }) => $.evolve({ error: reason }),
  },
  view,
});

/** The settings tab for how messages show what they draw and whether they load media from another origin. */
export const MediaNoDeps = MediaNoDepsInner;

export const Media = MediaNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ReadExternalMedia.layer,
      ReadMessageLook.layer,
      ChangeMessageLook.layer,
      SwitchExternalMedia.layer,
      SettleExternalMedia.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
