import { Command, Component, Head, Router, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import {
  AlertCircle,
  Archive,
  BookOpen,
  Check,
  Database,
  type IconNode,
  ImagePlus,
  KeyRound,
  Languages,
  ListOrdered,
  Palette,
  PlugZap,
  ScanText,
  SlidersHorizontal,
  Smile,
  UserRound,
  Volume2,
  X,
  Zap,
} from "lucide";
import { Taverne, withReason } from "../../api/Taverne.ts";
import { cn } from "../../components/ui/cn.ts";
import { glass } from "../../components/ui/glass.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { SettingsTag } from "../../queries/tags.ts";
import { AppRoute, SettingsSection } from "../../routes.ts";
import { classifyCallback, connectedMessage, OAuthCallback } from "./profiles/openRouterOAuth.ts";

const Connection = Component.lazy("Connection", () =>
  import("./profiles/Connection.ts").then((module) => module.Connection),
);
const Profiles = Component.lazy("Profiles", () =>
  import("./profiles/Profiles.ts").then((module) => module.Profiles),
);
const Generation = Component.lazy("Generation", () =>
  import("./Generation.ts").then((module) => module.Generation),
);
const Prompts = Component.lazy("Prompts", () =>
  import("./prompts/Prompts.ts").then((module) => module.Prompts),
);
const WorldsSettings = Component.lazy("WorldsSettings", () =>
  import("../worlds/WorldsSettings.ts").then((module) => module.WorldsSettings),
);
const Personas = Component.lazy("Personas", () =>
  import("./personas/Personas.ts").then((module) => module.Personas),
);
const Media = Component.lazy("Media", () => import("./Media.ts").then((module) => module.Media));
const QuickReplies = Component.lazy("QuickReplies", () =>
  import("./quickReplies/QuickReplies.ts").then((module) => module.QuickReplies),
);
const Speech = Component.lazy("Speech", () =>
  import("./extensions/Speech.ts").then((module) => module.Speech),
);
const Translate = Component.lazy("Translate", () =>
  import("./extensions/translate/Translate.ts").then((module) => module.Translate),
);
const Expressions = Component.lazy("Expressions", () =>
  import("./extensions/Expressions.ts").then((module) => module.Expressions),
);
const Images = Component.lazy("Images", () =>
  import("./extensions/Images.ts").then((module) => module.Images),
);
const Caption = Component.lazy("Caption", () =>
  import("./extensions/caption/Caption.ts").then((module) => module.Caption),
);
const Vectors = Component.lazy("Vectors", () =>
  import("./extensions/vectors/Vectors.ts").then((module) => module.Vectors),
);
const Backup = Component.lazy("Backup", () =>
  import("./backup/Backup.ts").then((module) => module.Backup),
);

interface SectionItem {
  readonly section: SettingsSection;
  readonly label: string;
  readonly hint: string;
  readonly icon: IconNode;
}

interface SectionGroup {
  readonly title: string;
  readonly items: ReadonlyArray<SectionItem>;
}

const groups: ReadonlyArray<SectionGroup> = [
  {
    title: "Model & prompts",
    items: [
      {
        section: "connection",
        label: "Connection",
        hint: "Provider, active key, and model",
        icon: PlugZap,
      },
      {
        section: "profiles",
        label: "Profiles & keys",
        hint: "Saved setups and all provider keys",
        icon: KeyRound,
      },
      {
        section: "generation",
        label: "Generation",
        hint: "Preset, samplers, and context length",
        icon: SlidersHorizontal,
      },
      {
        section: "prompts",
        label: "Prompts",
        hint: "System prompts and ordering",
        icon: ListOrdered,
      },
      {
        section: "worlds",
        label: "Lorebooks",
        hint: "Scan depth, token budget, and recursion",
        icon: BookOpen,
      },
    ],
  },
  {
    title: "Chat & appearance",
    items: [
      {
        section: "personas",
        label: "Personas",
        hint: "Identities you write as",
        icon: UserRound,
      },
      {
        section: "media",
        label: "Display & media",
        hint: "Templates, display regex, and external media",
        icon: Palette,
      },
      {
        section: "quick-replies",
        label: "Quick Replies",
        hint: "Shortcut buttons and scripts",
        icon: Zap,
      },
    ],
  },
  {
    title: "Extensions",
    items: [
      { section: "speech", label: "Speech", hint: "Voices and dictation", icon: Volume2 },
      { section: "translate", label: "Translation", hint: "Message translation", icon: Languages },
      {
        section: "expressions",
        label: "Expressions",
        hint: "Character emotion sprites",
        icon: Smile,
      },
      { section: "images", label: "Images", hint: "Image generation", icon: ImagePlus },
      {
        section: "caption",
        label: "Captioning",
        hint: "Automatic picture descriptions",
        icon: ScanText,
      },
      {
        section: "vectors",
        label: "Memory & Data Bank",
        hint: "Semantic recall and reference files",
        icon: Database,
      },
    ],
  },
  {
    title: "Workspace",
    items: [
      {
        section: "backup",
        label: "Backup & portability",
        hint: "Export or import a full SillyTavern .zip backup",
        icon: Archive,
      },
    ],
  },
];

const allSections = groups.flatMap((group) => group.items);

const defaultSection: SectionItem = {
  section: "connection",
  label: "Connection",
  hint: "Provider, active key, and model",
  icon: PlugZap,
};

const sectionOf = (section: SettingsSection): SectionItem =>
  allSections.find((item) => item.section === section) ?? defaultSection;

export const SettingsMessage = UiSchema.TaggedEnum({
  PickedSection: { section: SettingsSection },
  SucceededOAuth: { message: Schema.String },
  FailedOAuth: { reason: Schema.String },
  ClickedDismissOAuth: {},
});
export type SettingsMessage = typeof SettingsMessage.Type;

export class FinishOpenRouterOAuth extends Command.Service<FinishOpenRouterOAuth>()(
  "settings/FinishOpenRouterOAuth",
  {
    args: { code: Schema.String, state: Schema.String },
    success: SettingsMessage,
    invalidates: () => [SettingsTag],
  },
) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ code, state }) =>
        withReason(taverne.finishOpenRouterOAuth({ payload: { code, state } })).pipe(
          Effect.match({
            onSuccess: (shown) =>
              SettingsMessage.SucceededOAuth({ message: connectedMessage(shown) }),
            onFailure: (reason) => SettingsMessage.FailedOAuth({ reason }),
          }),
        );
    }),
  );
}

const OAuthNotice = Schema.Struct({
  tone: Schema.Literals(["working", "success", "error"]),
  message: Schema.String,
});
type OAuthNotice = typeof OAuthNotice.Type;

const SettingsModel = Schema.Struct({
  oauth: Schema.NullOr(OAuthNotice),
});
type SettingsModel = typeof SettingsModel.Type;

const SettingsDef = Html.component({
  name: "SettingsPage",
  props: Schema.Struct({
    section: SettingsSection,
    oauth: Schema.NullOr(OAuthCallback),
  }),
  model: SettingsModel,
  message: SettingsMessage,
  restore: (model) => ({ ...model, oauth: null }),
});

type H = Html.H<SettingsMessage>;

const OAuthBanner = (h: H, notice: OAuthNotice) =>
  h.div
    .class(
      cn(
        "flex items-center gap-3 rounded-xl border px-4 py-3 text-sm",
        notice.tone === "error"
          ? "border-destructive/40 bg-destructive/10 text-destructive"
          : "border-primary/40 bg-primary/10 text-foreground",
      ),
    )
    .attr("role", notice.tone === "error" ? "alert" : "status")
    .children(
      Icon(
        h,
        notice.tone === "error" ? AlertCircle : notice.tone === "success" ? Check : PlugZap,
        cn("size-4 shrink-0", notice.tone === "error" ? "text-destructive" : "text-primary"),
      ),
      h.p.class(cn("min-w-0 flex-1")).children(notice.message),
      notice.tone !== "working" &&
        h.button
          .class(
            cn(
              "inline-flex size-7 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
            ),
          )
          .attrs({ type: "button", "aria-label": "Dismiss notice" })
          .on("click", SettingsMessage.ClickedDismissOAuth())
          .children(Icon(h, X, "size-4")),
    );

const view = SettingsDef.fragment((h, model: SettingsModel) => {
  const current = h.props.section;
  const active = sectionOf(current);
  const fallback = (result: { readonly _tag: string }) =>
    h.p
      .class(cn("py-8 text-center text-sm text-muted-foreground"))
      .children(result._tag === "Failure" ? "This section failed to load." : "Loading…");

  return h.main
    .class(cn(glass, "flex min-w-0 flex-1 flex-col overflow-hidden md:flex-row"))
    .children(
      h.header
        .class(cn("flex h-14 shrink-0 items-center gap-3 border-b border-border px-3 md:hidden"))
        .children(
          h.h1.class(cn("font-serif text-lg")).children("Settings"),
          h.select
            .class(
              cn(
                "ml-auto h-9 min-w-0 flex-1 max-w-60 rounded-lg border border-border bg-input px-2.5 text-sm text-foreground",
              ),
            )
            .attr("aria-label", "Settings section")
            .value(current)
            .on("change", ({ value }) =>
              SettingsMessage.PickedSection({ section: value as SettingsSection }),
            )
            .children(
              ...groups.map((group) =>
                h.optgroup
                  .attr("label", group.title)
                  .children(
                    ...group.items.map((item) =>
                      h.option.attr("value", item.section).children(item.label),
                    ),
                  ),
              ),
            ),
        ),
      h.nav
        .class(
          cn(
            "hidden w-60 shrink-0 flex-col gap-5 overflow-y-auto border-r border-border p-3.5 md:flex",
          ),
        )
        .attr("aria-label", "Settings sections")
        .children(
          h.h1.class(cn("px-2.5 pt-1 font-serif text-xl")).children("Settings"),
          ...groups.map((group) =>
            h.div.class(cn("flex flex-col gap-0.5")).children(
              h.h2
                .class(
                  cn(
                    "px-2.5 pb-1 text-[11px] font-semibold tracking-wider text-muted-foreground/80 uppercase",
                  ),
                )
                .children(group.title),
              ...group.items.map(({ section, label, icon }) =>
                h.a
                  .class(
                    cn(
                      "flex h-9 items-center gap-2.5 rounded-lg px-2.5 text-sm text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
                      section === current && "bg-primary/15 font-medium text-foreground",
                    ),
                  )
                  .attrs({
                    href: AppRoute.print(AppRoute.Settings({ search: { section } })),
                    "aria-current": section === current ? "page" : undefined,
                  })
                  .children(
                    Icon(h, icon, cn("size-4 shrink-0", section === current && "text-primary")),
                    h.span.class(cn("truncate")).children(label),
                  ),
              ),
            ),
          ),
        ),
      h.div.class(cn("flex min-w-0 flex-1 flex-col overflow-y-auto")).children(
        h.div.class(cn("mx-auto flex w-full max-w-4xl flex-col gap-4 p-3 sm:p-6")).children(
          h.div
            .class(cn("flex items-center gap-3 pb-1"))
            .children(
              h.div
                .class(
                  cn(
                    "flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/15 text-primary",
                  ),
                )
                .children(Icon(h, active.icon, "size-4.5")),
              h.div
                .class(cn("min-w-0"))
                .children(
                  h.h2.class(cn("font-serif text-xl leading-tight")).children(active.label),
                  h.p.class(cn("text-xs text-muted-foreground")).children(active.hint),
                ),
            ),
          model.oauth !== null && OAuthBanner(h, model.oauth),
          h.keepAlive((s) => {
            switch (current) {
              case "connection":
                return Connection(s, { key: "connection", fallback });
              case "generation":
                return Generation(s, { key: "generation", fallback });
              case "prompts":
                return Prompts(s, { key: "prompts", fallback });
              case "worlds":
                return WorldsSettings(s, { key: "worlds", fallback });
              case "profiles":
                return Profiles(s, { key: "profiles", fallback });
              case "personas":
                return Personas(s, { key: "personas", fallback });
              case "speech":
                return Speech(s, { key: "speech", fallback });
              case "translate":
                return Translate(s, { key: "translate", fallback });
              case "expressions":
                return Expressions(s, { key: "expressions", fallback });
              case "images":
                return Images(s, { key: "images", fallback });
              case "quick-replies":
                return QuickReplies(s, { key: "quick-replies", fallback });
              case "media":
                return Media(s, { key: "media", fallback });
              case "caption":
                return Caption(s, { key: "caption", fallback });
              case "vectors":
                return Vectors(s, { key: "vectors", fallback });
              case "backup":
                return Backup(s, { key: "backup", fallback });
            }
          }),
        ),
      ),
    );
});

/** The settings page: grouped sidebar navigation with lazy, kept-alive sections. */
export const SettingsPageNoDeps = SettingsDef.make({
  init: ($) => {
    const callback = $.props.oauth;
    if (callback === null) return { oauth: null };
    const clearUrl = Router.replace(
      AppRoute,
      AppRoute.Settings({ search: { section: $.props.section } }),
    ).pipe(Command.asNoop);
    const classified = classifyCallback(callback);
    if (classified._tag === "Error") {
      return $.set({ oauth: { tone: "error", message: classified.message } }).run(clearUrl);
    }
    return $.set({
      oauth: { tone: "working", message: "Finishing OpenRouter sign-in…" },
    }).run(
      clearUrl,
      FinishOpenRouterOAuth.make({ code: classified.code, state: classified.state }),
    );
  },
  update: {
    PickedSection: ($, { section }) =>
      $.run(Router.push(AppRoute, AppRoute.Settings({ search: { section } })).pipe(Command.asNoop)),
    SucceededOAuth: ($, { message }) => $.evolve({ oauth: { tone: "success", message } }),
    FailedOAuth: ($, { reason }) => $.evolve({ oauth: { tone: "error", message: reason } }),
    ClickedDismissOAuth: ($) => $.evolve({ oauth: null }),
  },
  head: ({ props }) => [Head.title(`${sectionOf(props.section).label} · Settings`)],
  view,
});

export const SettingsPage = SettingsPageNoDeps.pipe(
  Component.provide(FinishOpenRouterOAuth.layer.pipe(Layer.provide(Taverne.layer()))),
);
