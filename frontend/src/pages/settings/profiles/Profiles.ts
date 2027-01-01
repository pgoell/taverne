import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Plug, Trash2 } from "lucide";
import { Profiles_Profile } from "../../../api/generated.ts";
import { Taverne, withReason } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { input, Note, Panel, quietButton, saveButton } from "../../../components/ui/Panel.ts";
import { ListProfiles } from "../../../queries/settings/connection/ListProfiles.ts";
import { SettingsTag } from "../../../queries/tags.ts";
import { Keys } from "./Keys.ts";

const ProfilesMessage = UiSchema.TaggedEnum({
  UpdatedName: { text: Schema.String },
  SubmittedCapture: {},
  ClickedApply: { id: Schema.String },
  ClickedRename: { id: Schema.String, name: Schema.String },
  UpdatedRename: { text: Schema.String },
  SubmittedRename: {},
  ClickedCancelRename: {},
  ClickedDelete: { id: Schema.String },
  ClickedConfirmDelete: { id: Schema.String },
  ClickedKeepProfile: {},
  SucceededChangeProfiles: { what: Schema.String },
  FailedChangeProfiles: { reason: Schema.String },
});
type ProfilesMessage = typeof ProfilesMessage.Type;

const Change = Schema.Union([
  Schema.TaggedStruct("Capture", { name: Schema.String }),
  Schema.TaggedStruct("Apply", { id: Schema.String }),
  Schema.TaggedStruct("Rename", { id: Schema.String, profile: Profiles_Profile }),
  Schema.TaggedStruct("Delete", { id: Schema.String }),
]);

const appliedNote = (name: string, skipped: ReadonlyArray<string>) =>
  skipped.length === 0
    ? `${name} is in use.`
    : `${name} is in use. Left as they were: ${skipped.join("; ")}.`;

class ChangeProfiles extends Command.Service<ChangeProfiles>()("settings/ChangeProfiles", {
  args: { change: Change },
  success: ProfilesMessage,
  mode: "queue",
  invalidates: () => [SettingsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ change }) => {
        const call: Effect.Effect<string, string> =
          change._tag === "Capture"
            ? withReason(
                Effect.map(
                  taverne.captureProfile({ payload: { name: change.name, mode: "cc" } }),
                  (profile) => `${profile.name} keeps the connection in use now.`,
                ),
              )
            : change._tag === "Apply"
              ? withReason(
                  Effect.map(taverne.applyProfile(change.id, undefined), ({ profile, skipped }) =>
                    appliedNote(profile.name, skipped),
                  ),
                )
              : change._tag === "Rename"
                ? withReason(
                    Effect.map(
                      taverne.replaceProfile(change.id, { payload: change.profile }),
                      (profile) => `Renamed to ${profile.name}.`,
                    ),
                  )
                : withReason(
                    Effect.as(
                      taverne.deleteProfile(change.id, undefined),
                      "The profile is deleted.",
                    ),
                  );
        return call.pipe(
          Effect.match({
            onSuccess: (what) => ProfilesMessage.SucceededChangeProfiles({ what }),
            onFailure: (reason) => ProfilesMessage.FailedChangeProfiles({ reason }),
          }),
        );
      };
    }),
  );
}

const Renaming = Schema.Struct({ id: Schema.String, name: Schema.String });

const ProfilesModel = Schema.Struct({
  name: Schema.String,
  renaming: Schema.NullOr(Renaming),
  deleting: Schema.String,
  status: Schema.String,
  error: Schema.String,
});
type ProfilesModel = typeof ProfilesModel.Type;

const ProfilesDef = Html.component({
  name: "Profiles",
  model: ProfilesModel,
  message: ProfilesMessage,
  queries: { profiles: { query: ListProfiles, args: () => ({}) } },
});

type H = Html.H<ProfilesMessage>;

const tiny = cn(quietButton, "h-9 px-2.5 text-xs sm:h-8");

const summary = (profile: Profiles_Profile) =>
  [profile.api, profile.model, profile.preset]
    .filter((part): part is string => typeof part === "string" && part !== "")
    .join(" · ") || "No settings captured";

const RenameForm = (h: H, renaming: typeof Renaming.Type) =>
  h.form
    .class(cn("flex flex-1 flex-wrap items-center gap-2"))
    .on("submit", ProfilesMessage.SubmittedRename())
    .children(
      h.input
        .class(cn(input, "min-w-36 flex-1 sm:h-8"))
        .attrs({ "aria-label": "Profile name" })
        .value(renaming.name)
        .on("input", ({ value }) => ProfilesMessage.UpdatedRename({ text: value })),
      h.button
        .class(cn(saveButton, "h-9 px-3 text-xs sm:h-8"))
        .attr("type", "submit")
        .disabled(renaming.name.trim() === "")
        .children("Save"),
      h.button
        .class(tiny)
        .attr("type", "button")
        .on("click", ProfilesMessage.ClickedCancelRename())
        .children("Cancel"),
    );

const Row = (h: H, profile: Profiles_Profile, id: string, model: ProfilesModel, inUse: boolean) =>
  h.div
    .class(
      cn(
        "flex flex-wrap items-center gap-x-3 gap-y-2 rounded-lg border border-border bg-black/15 px-3 py-2.5",
        inUse && "border-primary/40 bg-primary/8",
      ),
    )
    .children(
      model.renaming?.id === id
        ? RenameForm(h, model.renaming)
        : h.span
            .class(cn("flex min-w-0 flex-1 basis-48 flex-col"))
            .children(
              h.span
                .class(cn("flex items-center gap-2 text-sm font-medium"))
                .children(
                  h.span.class(cn("truncate")).children(profile.name),
                  inUse &&
                    h.span
                      .class(
                        cn(
                          "shrink-0 rounded-full bg-primary/15 px-2 py-0.5 text-xs font-normal text-primary",
                        ),
                      )
                      .children("In use"),
                ),
              h.span
                .class(cn("truncate font-mono text-xs text-muted-foreground"))
                .children(summary(profile)),
            ),
      model.renaming?.id !== id &&
        h.span.class(cn("ml-auto flex flex-wrap items-center gap-1")).children(
          h.button
            .class(cn(tiny, !inUse && "text-foreground"))
            .attr("type", "button")
            .on("click", ProfilesMessage.ClickedApply({ id }))
            .children(Icon(h, Plug, "size-3.5"), inUse ? "Apply again" : "Apply"),
          h.button
            .class(tiny)
            .attr("type", "button")
            .on("click", ProfilesMessage.ClickedRename({ id, name: profile.name }))
            .children("Rename"),
          model.deleting === id
            ? h.button
                .class(cn(tiny, "text-destructive hover:text-destructive"))
                .attr("type", "button")
                .on("click", ProfilesMessage.ClickedConfirmDelete({ id }))
                .children("Delete")
            : h.button
                .class(cn(tiny, "hover:text-destructive"))
                .attrs({ type: "button", "aria-label": `Delete ${profile.name}`, title: "Delete" })
                .on("click", ProfilesMessage.ClickedDelete({ id }))
                .children(Icon(h, Trash2, "size-3.5")),
          model.deleting === id &&
            h.button
              .class(tiny)
              .attr("type", "button")
              .on("click", ProfilesMessage.ClickedKeepProfile())
              .children("Keep"),
        ),
    );

const view = ProfilesDef.fragment((h, model: ProfilesModel) => {
  const listed = AsyncResult.getOrElse(h.queries.profiles, () => undefined);
  const profiles = (listed?.profiles ?? []).flatMap((profile) =>
    profile.id === undefined ? [] : [{ profile, id: profile.id }],
  );
  return h.div.class(cn("flex flex-col gap-4")).children(
    Panel(
      h,
      "Connection profiles",
      "A provider, model, preset and key under one name, shared with SillyTavern's connection manager. Apply one to switch to it.",
    ).children(
      AsyncResult.isFailure(h.queries.profiles)
        ? Note(h, "The profiles did not load.", "error")
        : profiles.length === 0
          ? Note(
              h,
              listed === undefined
                ? "Loading…"
                : "No profiles yet. Save the connection in use as the first one.",
            )
          : h.div
              .class(cn("flex flex-col gap-2"))
              .children(
                ...profiles.map(({ profile, id }) =>
                  Row(h, profile, id, model, listed?.selected === id),
                ),
              ),
      h.form
        .class(cn("flex flex-col gap-2 sm:flex-row"))
        .on("submit", ProfilesMessage.SubmittedCapture())
        .children(
          h.input
            .class(input)
            .attrs({
              "aria-label": "New profile name",
              placeholder: "Name for the connection in use",
            })
            .value(model.name)
            .on("input", ({ value }) => ProfilesMessage.UpdatedName({ text: value })),
          h.button
            .class(cn(saveButton, "justify-center"))
            .attr("type", "submit")
            .disabled(model.name.trim() === "")
            .children("Save as profile"),
        ),
      Note(h, model.error, "error"),
      Note(h, model.status),
    ),
    Keys(h, {}),
  );
});

const ProfilesNoDepsInner = ProfilesDef.make({
  init: () => ({ name: "", renaming: null, deleting: "", status: "", error: "" }),
  update: {
    UpdatedName: ($, { text }) => $.evolve({ name: text }),
    SubmittedCapture: ($) => {
      const name = $.model.name.trim();
      return name === ""
        ? $.model
        : $.evolve({ name: "", status: "", error: "" }).run(
            ChangeProfiles.make({ change: { _tag: "Capture", name } }),
          );
    },
    ClickedApply: ($, { id }) =>
      $.evolve({ status: "", error: "" }).run(
        ChangeProfiles.make({ change: { _tag: "Apply", id } }),
      ),
    ClickedRename: ($, { id, name }) => $.evolve({ renaming: { id, name }, deleting: "" }),
    UpdatedRename: ($, { text }) =>
      $.evolve({
        renaming: (renaming) => (renaming === null ? null : { ...renaming, name: text }),
      }),
    SubmittedRename: ($) => {
      const renaming = $.model.renaming;
      const profile = AsyncResult.getOrElse($.queries.profiles, () => undefined)?.profiles.find(
        (profile) => profile.id === renaming?.id,
      );
      if (renaming === null || profile === undefined || renaming.name.trim() === "") return $.model;
      return $.evolve({ renaming: null, status: "", error: "" }).run(
        ChangeProfiles.make({
          change: {
            _tag: "Rename",
            id: renaming.id,
            profile: { ...profile, name: renaming.name.trim() },
          },
        }),
      );
    },
    ClickedCancelRename: ($) => $.evolve({ renaming: null }),
    ClickedDelete: ($, { id }) => $.evolve({ deleting: id, renaming: null }),
    ClickedConfirmDelete: ($, { id }) =>
      $.evolve({ deleting: "", status: "", error: "" }).run(
        ChangeProfiles.make({ change: { _tag: "Delete", id } }),
      ),
    ClickedKeepProfile: ($) => $.evolve({ deleting: "" }),
    SucceededChangeProfiles: ($, { what }) => $.evolve({ status: what, error: "" }),
    FailedChangeProfiles: ($, { reason }) => $.evolve({ status: "", error: reason }),
  },
  view,
});

/** The settings tab for connection profiles and the provider keys they use. */
export const ProfilesNoDeps = ProfilesNoDepsInner;

export const Profiles = ProfilesNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ListProfiles.layer, ChangeProfiles.layer).pipe(Layer.provide(Taverne.layer())),
  ),
);
