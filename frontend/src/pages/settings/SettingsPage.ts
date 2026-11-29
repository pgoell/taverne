import type { Html } from "@effect/ui/html";
import {
  type IconNode,
  KeyRound,
  ListOrdered,
  PlugZap,
  SlidersHorizontal,
  UserRound,
  Volume2,
} from "lucide";
import { cn } from "../../components/ui/cn.ts";
import { glass } from "../../components/ui/glass.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { AppRoute, type SettingsSection } from "../../routes.ts";
import { Speech } from "./extensions/Speech.ts";
import { Generation } from "./Generation.ts";
import { Personas } from "./Personas.ts";
import { Connection } from "./profiles/Connection.ts";
import { Profiles } from "./profiles/Profiles.ts";
import { Prompts } from "./prompts/Prompts.ts";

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
];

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
      .children(
        h.div
          .class(cn("mx-auto max-w-3xl p-3 sm:p-6"))
          .children(
            current === "connection"
              ? Connection(h, { key: "connection" })
              : current === "generation"
                ? Generation(h, { key: "generation" })
                : current === "prompts"
                  ? Prompts(h, { key: "prompts" })
                  : current === "profiles"
                    ? Profiles(h, { key: "profiles" })
                    : current === "speech"
                      ? Speech(h, { key: "speech" })
                      : Personas(h, { key: "personas" }),
          ),
      ),
  );
