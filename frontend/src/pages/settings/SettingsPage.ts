import type { Html } from "@effect/ui/html";
import {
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
  Zap,
} from "lucide";
import { cn } from "../../components/ui/cn.ts";
import { glass } from "../../components/ui/glass.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { AppRoute, type SettingsSection } from "../../routes.ts";
import { Caption } from "./extensions/caption/Caption.ts";
import { Expressions } from "./extensions/Expressions.ts";
import { Images } from "./extensions/Images.ts";
import { Speech } from "./extensions/Speech.ts";
import { Translate } from "./extensions/translate/Translate.ts";
import { Generation } from "./Generation.ts";
import { Media } from "./Media.ts";
import { Personas } from "./Personas.ts";
import { Connection } from "./profiles/Connection.ts";
import { Profiles } from "./profiles/Profiles.ts";
import { Prompts } from "./prompts/Prompts.ts";
import { QuickReplies } from "./quickReplies/QuickReplies.ts";

const sections: ReadonlyArray<{
  readonly section: SettingsSection;
  readonly label: string;
  readonly icon: IconNode;
}> = [
  { section: "connection", label: "Connection", icon: PlugZap },
  { section: "generation", label: "Generation", icon: SlidersHorizontal },
  { section: "prompts", label: "Prompts", icon: ListOrdered },
  { section: "profiles", label: "Profiles & keys", icon: KeyRound },
  { section: "personas", label: "Personas", icon: UserRound },
  { section: "speech", label: "Speech", icon: Volume2 },
  { section: "translate", label: "Translation", icon: Languages },
  { section: "expressions", label: "Expressions", icon: Smile },
  { section: "images", label: "Images", icon: ImagePlus },
  { section: "quick-replies", label: "Quick Replies", icon: Zap },
  { section: "media", label: "Display & media", icon: Palette },
  { section: "caption", label: "Captioning", icon: ScanText },
];

const Pane = <M>(h: Html.H<M>, current: SettingsSection) => {
  switch (current) {
    case "connection":
      return Connection(h, { key: "connection" });
    case "generation":
      return Generation(h, { key: "generation" });
    case "prompts":
      return Prompts(h, { key: "prompts" });
    case "profiles":
      return Profiles(h, { key: "profiles" });
    case "speech":
      return Speech(h, { key: "speech" });
    case "translate":
      return Translate(h, { key: "translate" });
    case "expressions":
      return Expressions(h, { key: "expressions" });
    case "images":
      return Images(h, { key: "images" });
    case "personas":
      return Personas(h, { key: "personas" });
    case "quick-replies":
      return QuickReplies(h, { key: "quick-replies" });
    case "media":
      return Media(h, { key: "media" });
    case "caption":
      return Caption(h, { key: "caption" });
  }
};

/** The settings page: a tab per section, each a component of its own. */
export const SettingsPage = <M>(h: Html.H<M>, current: SettingsSection) =>
  h.main.class(cn(glass, "flex min-w-0 flex-1 flex-col overflow-hidden")).children(
    h.header
      .class(
        cn(
          "flex h-14 shrink-0 items-center gap-1 overflow-x-auto border-b border-border px-3 sm:px-5",
        ),
      )
      .children(
        h.h1.class(cn("mr-4 hidden font-serif text-lg sm:block")).children("Settings"),
        ...sections.map(({ section, label, icon }) =>
          h.a
            .class(
              cn(
                "inline-flex h-8 shrink-0 items-center gap-2 rounded-md px-3 text-sm text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
                section === current && "bg-accent text-foreground",
              ),
            )
            .attrs({
              href: AppRoute.print(AppRoute.Settings({ search: { section } })),
              "aria-current": section === current ? "page" : undefined,
            })
            .children(Icon(h, icon, "size-4"), label),
        ),
      ),
    h.div
      .class(cn("flex-1 overflow-y-auto"))
      .children(h.div.class(cn("mx-auto max-w-3xl p-3 sm:p-6")).children(Pane(h, current))),
  );
