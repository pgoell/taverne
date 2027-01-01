import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Plug } from "lucide";
import { Taverne, withReason } from "../../../../api/Taverne.ts";
import { cn } from "../../../../components/ui/cn.ts";
import { Icon } from "../../../../components/ui/Icon.ts";
import { ListProfiles } from "../../../../queries/settings/connection/ListProfiles.ts";
import { SettingsTag } from "../../../../queries/tags.ts";

const ProfileSwitcherMessage = UiSchema.TaggedEnum({
  PickedProfile: { id: Schema.String },
  SucceededApply: { name: Schema.String },
  FailedApply: { reason: Schema.String },
});

class ApplyChatProfile extends Command.Service<ApplyChatProfile>()("chat/ApplyProfile", {
  args: { id: Schema.String },
  success: ProfileSwitcherMessage,
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ id }) =>
        withReason(taverne.applyProfile(id, undefined)).pipe(
          Effect.match({
            onSuccess: ({ profile }) =>
              ProfileSwitcherMessage.SucceededApply({ name: profile.name }),
            onFailure: (reason) => ProfileSwitcherMessage.FailedApply({ reason }),
          }),
        );
    }),
  );
}

const ProfileSwitcherModel = Schema.Struct({
  applying: Schema.Boolean,
  status: Schema.String,
  error: Schema.String,
});

const ProfileSwitcherDef = Html.component({
  name: "ProfileSwitcher",
  model: ProfileSwitcherModel,
  message: ProfileSwitcherMessage,
  queries: { profiles: { query: ListProfiles, args: () => ({}) } },
});

/** Compact connection-profile picker embedded inside the chat menu. */
export const ProfileSwitcherNoDeps = ProfileSwitcherDef.make({
  init: () => ({ applying: false, status: "", error: "" }),
  update: {
    PickedProfile: ($, { id }) =>
      id === "" || $.model.applying
        ? $.model
        : $.evolve({ applying: true, status: "", error: "" }).run(ApplyChatProfile.make({ id })),
    SucceededApply: ($, { name }) => $.evolve({ applying: false, status: name, error: "" }),
    FailedApply: ($, { reason }) => $.evolve({ applying: false, error: reason }),
  },
  view: (h, model) => {
    const listed = AsyncResult.getOrElse(h.queries.profiles, () => undefined);
    const items = listed?.profiles ?? [];
    if (items.length === 0) return h.div.class(cn("contents"));
    const active = listed?.selected ?? "";
    return h.div.class(cn("flex flex-col gap-1 px-2 py-1.5")).children(
      h.label
        .class(cn("flex items-center gap-1.5 text-[11px] font-medium text-muted-foreground"))
        .children(
          Icon(h, Plug, "size-3"),
          "Connection profile",
          (model.applying || model.status !== "") &&
            h.span
              .class(cn("ml-auto truncate text-primary"))
              .children(model.applying ? "Applying…" : `Applied`),
        ),
      h.select
        .class(
          cn(
            "h-10 w-full rounded-md border border-border bg-input px-2.5 text-base text-foreground outline-none focus:border-primary/50 disabled:opacity-50 sm:h-8 sm:px-2 sm:text-xs",
          ),
        )
        .attr("aria-label", "Switch connection profile")
        .disabled(model.applying)
        .value(active)
        .on("change", ({ value }) => ProfileSwitcherMessage.PickedProfile({ id: value }))
        .children(
          active === "" && h.option.attr("value", "").children("Custom connection"),
          ...items.map((profile) => h.option.attr("value", profile.id).children(profile.name)),
        ),
      model.error !== "" &&
        h.p.class(cn("text-[11px] text-destructive")).attr("role", "alert").children(model.error),
    );
  },
});

export const ProfileSwitcher = ProfileSwitcherNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ListProfiles.layer, ApplyChatProfile.layer).pipe(Layer.provide(Taverne.layer())),
  ),
);
