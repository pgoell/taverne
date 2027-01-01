import { Command, Component, Head, Router, UiSchema } from "@effect/ui";
import { Html, HtmlSubscription } from "@effect/ui/html";
import { Effect, Layer, Schema } from "effect";
import {
  AlertCircle,
  Archive,
  BookOpen,
  Check,
  ChevronDown,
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
import { pageSurface } from "../../components/ui/glass.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { SettingsTag } from "../../queries/tags.ts";
import { AppRoute, SettingsSection } from "../../routes.ts";
import { classifyCallback, connectedMessage, OAuthCallback } from "./profiles/openRouterOAuth.ts";

const lazy = <K extends string, M extends Record<K, Component.Any>>(
  name: string,
  load: () => Promise<M>,
  key: K,
) => Component.lazy(name, () => load().then((m) => m[key]));

const Connection = lazy("Connection", () => import("./profiles/Connection.ts"), "Connection");
const Profiles = lazy("Profiles", () => import("./profiles/Profiles.ts"), "Profiles");
const Generation = lazy("Generation", () => import("./Generation.ts"), "Generation");
const Prompts = lazy("Prompts", () => import("./prompts/Prompts.ts"), "Prompts");
const WorldsSettings = lazy(
  "WorldsSettings",
  () => import("../worlds/WorldsSettings.ts"),
  "WorldsSettings",
);
const Personas = lazy("Personas", () => import("./personas/Personas.ts"), "Personas");
const Media = lazy("Media", () => import("./Media.ts"), "Media");
const QuickReplies = lazy(
  "QuickReplies",
  () => import("./quickReplies/QuickReplies.ts"),
  "QuickReplies",
);
const Speech = lazy("Speech", () => import("./extensions/Speech.ts"), "Speech");
const Translate = lazy(
  "Translate",
  () => import("./extensions/translate/Translate.ts"),
  "Translate",
);
const Expressions = lazy("Expressions", () => import("./extensions/Expressions.ts"), "Expressions");
const Images = lazy("Images", () => import("./extensions/Images.ts"), "Images");
const Caption = lazy("Caption", () => import("./extensions/caption/Caption.ts"), "Caption");
const Vectors = lazy("Vectors", () => import("./extensions/vectors/Vectors.ts"), "Vectors");
const Backup = lazy("Backup", () => import("./backup/Backup.ts"), "Backup");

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
  ToggledMobileNav: {},
  ClosedMobileNav: {},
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
  mobileNavOpen: Schema.Boolean,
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
  restore: (model) => ({ ...model, oauth: null, mobileNavOpen: false }),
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
              "inline-flex size-9 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:size-7",
            ),
          )
          .attrs({ type: "button", "aria-label": "Dismiss notice" })
          .on("click", SettingsMessage.ClickedDismissOAuth())
          .children(Icon(h, X, "size-4")),
    );

const sectionHeading = cn(
  "px-2.5 pb-1 text-[11px] font-semibold tracking-wider text-muted-foreground/80 uppercase",
);

const MobileNavSheet = (h: H, current: SettingsSection) =>
  h.div.class(cn("md:hidden")).children(
    h.div
      .class(cn("fixed inset-0 z-30 bg-black/55 backdrop-blur-xs"))
      .on("click", SettingsMessage.ClosedMobileNav())
      .children(),
    h.div
      .class(
        cn(
          "fixed inset-x-0 bottom-0 z-40 flex max-h-[82dvh] flex-col gap-3 overflow-y-auto rounded-t-2xl border-t border-border bg-popover px-4 pt-2.5 pb-[max(1rem,env(safe-area-inset-bottom))] shadow-2xl backdrop-blur-xl",
        ),
      )
      .attrs({ role: "dialog", "aria-label": "Settings sections" })
      .children(
        h.div
          .class(cn("mx-auto h-1 w-9 shrink-0 rounded-full bg-border"))
          .attr("aria-hidden", "true"),
        h.div.class(cn("flex items-center justify-between gap-2")).children(
          h.span.class(cn("font-serif text-lg font-medium")).children("Settings"),
          h.button
            .class(
              cn(
                "flex size-9 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
              ),
            )
            .attrs({ type: "button", "aria-label": "Close settings sections" })
            .on("click", SettingsMessage.ClosedMobileNav())
            .children(Icon(h, X, "size-4")),
        ),
        ...groups.map((group) =>
          h.div.class(cn("flex flex-col gap-1")).children(
            h.h2.class(sectionHeading).children(group.title),
            ...group.items.map(({ section, label, hint, icon }) =>
              h.button
                .class(
                  cn(
                    "flex min-h-11 items-center gap-3 rounded-xl px-2.5 py-2 text-left transition-colors",
                    section === current
                      ? "bg-primary/15 text-foreground"
                      : "text-foreground/90 hover:bg-accent",
                  ),
                )
                .attrs({ type: "button", "aria-current": section === current ? "page" : undefined })
                .on("click", SettingsMessage.PickedSection({ section }))
                .children(
                  h.span
                    .class(
                      cn(
                        "flex size-8 shrink-0 items-center justify-center rounded-lg",
                        section === current
                          ? "bg-primary/20 text-primary"
                          : "bg-muted text-muted-foreground",
                      ),
                    )
                    .children(Icon(h, icon, "size-4")),
                  h.span
                    .class(cn("min-w-0 flex-1"))
                    .children(
                      h.span.class(cn("block truncate text-sm font-medium")).children(label),
                      h.span
                        .class(cn("block truncate text-xs text-muted-foreground"))
                        .children(hint),
                    ),
                  section === current && Icon(h, Check, "size-4 shrink-0 text-primary"),
                ),
            ),
          ),
        ),
      ),
  );

const view = SettingsDef.fragment((h, model: SettingsModel) => {
  const current = h.props.section;
  const active = sectionOf(current);
  const fallback = (result: { readonly _tag: string }) =>
    h.p
      .class(cn("py-8 text-center text-sm text-muted-foreground"))
      .children(result._tag === "Failure" ? "This section failed to load." : "Loading…");

  return h.main
    .class(cn(pageSurface, "flex min-w-0 flex-1 flex-col overflow-hidden md:flex-row"))
    .children(
      model.mobileNavOpen && MobileNavSheet(h, current),
      h.header
        .class(
          cn(
            "flex min-h-14 shrink-0 items-center gap-2.5 border-b border-border px-3 py-2 md:hidden",
          ),
        )
        .children(
          h.button
            .class(
              cn(
                "flex min-w-0 flex-1 items-center gap-2.5 rounded-xl bg-black/15 px-2.5 py-1.5 text-left transition-colors hover:bg-accent",
              ),
            )
            .attrs({
              type: "button",
              "aria-label": "Settings section",
              "aria-expanded": model.mobileNavOpen ? "true" : "false",
            })
            .on("click", SettingsMessage.ToggledMobileNav())
            .children(
              h.span
                .class(
                  cn(
                    "flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary/15 text-primary",
                  ),
                )
                .children(Icon(h, active.icon, "size-4")),
              h.span
                .class(cn("min-w-0 flex-1"))
                .children(
                  h.span
                    .class(cn("block truncate font-serif text-base leading-tight text-foreground"))
                    .children(active.label),
                  h.span
                    .class(cn("block truncate text-[11px] text-muted-foreground"))
                    .children(active.hint),
                ),
              Icon(
                h,
                ChevronDown,
                cn(
                  "size-4 shrink-0 text-muted-foreground transition-transform",
                  model.mobileNavOpen && "rotate-180",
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
              h.h2.class(sectionHeading).children(group.title),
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
            .class(cn("hidden items-center gap-3 pb-1 md:flex"))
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
            const props = { key: current, fallback };
            switch (current) {
              case "connection":
                return Connection(s, props);
              case "generation":
                return Generation(s, props);
              case "prompts":
                return Prompts(s, props);
              case "worlds":
                return WorldsSettings(s, props);
              case "profiles":
                return Profiles(s, props);
              case "personas":
                return Personas(s, props);
              case "speech":
                return Speech(s, props);
              case "translate":
                return Translate(s, props);
              case "expressions":
                return Expressions(s, props);
              case "images":
                return Images(s, props);
              case "quick-replies":
                return QuickReplies(s, props);
              case "media":
                return Media(s, props);
              case "caption":
                return Caption(s, props);
              case "vectors":
                return Vectors(s, props);
              case "backup":
                return Backup(s, props);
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
    if (callback === null) return { oauth: null, mobileNavOpen: false };
    const clearUrl = Router.replace(
      AppRoute,
      AppRoute.Settings({ search: { section: $.props.section } }),
    ).pipe(Command.asNoop);
    const classified = classifyCallback(callback);
    if (classified._tag === "Error") {
      return $.set({
        oauth: { tone: "error", message: classified.message },
        mobileNavOpen: false,
      }).run(clearUrl);
    }
    return $.set({
      oauth: { tone: "working", message: "Finishing OpenRouter sign-in…" },
      mobileNavOpen: false,
    }).run(
      clearUrl,
      FinishOpenRouterOAuth.make({ code: classified.code, state: classified.state }),
    );
  },
  subscriptions: ({ model }) =>
    model.mobileNavOpen
      ? [
          HtmlSubscription.onDocument(
            "keydown",
            ({ key, defaultPrevented }) =>
              key === "Escape" && !defaultPrevented ? SettingsMessage.ClosedMobileNav() : undefined,
            { preventDefault: true },
          ),
        ]
      : [],
  update: {
    PickedSection: ($, { section }) =>
      $.evolve({ mobileNavOpen: false }).run(
        Router.push(AppRoute, AppRoute.Settings({ search: { section } })).pipe(Command.asNoop),
      ),
    ToggledMobileNav: ($) => $.evolve({ mobileNavOpen: (open) => !open }),
    ClosedMobileNav: ($) => $.evolve({ mobileNavOpen: false }),
    SucceededOAuth: ($, { message }) => $.evolve({ oauth: { tone: "success", message } }),
    FailedOAuth: ($, { reason }) => $.evolve({ oauth: { tone: "error", message: reason } }),
    ClickedDismissOAuth: ($) => $.evolve({ oauth: null }),
  },
  head: ({ props }) => [Head.title(`${sectionOf(props.section).label} - Settings`)],
  view,
});

export const SettingsPage = SettingsPageNoDeps.pipe(
  Component.provide(FinishOpenRouterOAuth.layer.pipe(Layer.provide(Taverne.layer()))),
);
