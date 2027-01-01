import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Predicate, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Check, ChevronDown, Search, Settings2, Star } from "lucide";
import type { Personas_Listed, Personas_Shown } from "../../../api/generated.ts";
import { personaThumbnailUrl, Taverne, thumbnailUrl, withReason } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { ListPersonas } from "../../../queries/settings/ListPersonas.ts";
import { ChatsTag } from "../../../queries/tags.ts";
import { AppRoute } from "../../../routes.ts";
import type { Message } from "../messages/Message.ts";

/**
 * The avatar of the persona locked to a chat, `chat_metadata.persona`. The
 * header comes from a file SillyTavern and hand edits also write, so anything
 * but a non-empty string reads as no persona.
 */
export const lockedPersona = (header: unknown): string | null => {
  const metadata: unknown = Predicate.hasProperty(header, "chat_metadata")
    ? header.chat_metadata
    : undefined;
  const persona: unknown = Predicate.hasProperty(metadata, "persona")
    ? metadata.persona
    : undefined;
  return Predicate.isString(persona) && persona !== "" ? persona : null;
};

/**
 * The persona a chat is written with: the one locked to it, else the default
 * one, else the selected one, as the server's `personas::for_chat` picks it.
 * An avatar no listed persona has falls through to the next, which is how the
 * server treats a chat locked to a persona that is gone.
 */
export const personaFor = (
  listed: Personas_Listed | undefined,
  locked: string | null,
): Personas_Shown | undefined => {
  if (listed === undefined) return undefined;
  const byAvatar = (avatar: string | null | undefined) =>
    typeof avatar === "string"
      ? listed.personas.find((persona) => persona.avatar === avatar)
      : undefined;
  return byAvatar(locked) ?? byAvatar(listed.default) ?? byAvatar(listed.active);
};

/** What the reader sees a persona called: its name, else the picture file it is kept under, else "You". */
export const personaNameOf = (persona: Personas_Shown | undefined): string => {
  if (persona === undefined) return "You";
  return persona.name !== undefined && persona.name !== "" ? persona.name : persona.avatar;
};

/**
 * The name the user's messages carry. With no persona it is `User`, where the
 * server's `personas::user_name` ends too, so a message sent keeps its name
 * once it is saved.
 */
export const userNameOf = (persona: Personas_Shown | undefined): string =>
  persona === undefined ? "User" : personaNameOf(persona);

/** The one or two letters shown where there is no picture. */
export const initialsOf = (name: string): string =>
  name
    .split(/\s+/)
    .slice(0, 2)
    .map((word) => word.charAt(0).toUpperCase())
    .join("");

/**
 * The picture one of the user's messages shows. A message sent under another
 * character's name and picture, as `/sendas` sends one, carries that card in
 * `original_avatar`. One that forces a picture taverne does not serve, such as
 * SillyTavern's own `img/five.png`, shows its initials rather than claim to be
 * the persona.
 */
export const userPicture = (
  message: Message,
  persona: Personas_Shown | undefined,
): string | undefined => {
  if (message.original_avatar !== undefined) return thumbnailUrl(message.original_avatar);
  if (message.force_avatar !== undefined) return undefined;
  return persona === undefined ? undefined : personaThumbnailUrl(persona.avatar);
};

/** A round picture, falling back to the initials of the name under it. */
export const PersonaFace = <M>(
  h: Html.H<M>,
  options: {
    readonly picture: string | undefined;
    readonly name: string;
    readonly className?: string;
  },
) =>
  h.div
    .class(
      cn(
        "relative flex shrink-0 items-center justify-center overflow-hidden rounded-full bg-primary/25 font-semibold ring-2 ring-border",
        options.className,
      ),
    )
    .attr("aria-hidden", "true")
    .children(
      initialsOf(options.name),
      options.picture !== undefined &&
        h.div
          .class(cn("absolute inset-0 bg-cover bg-top bg-(image:--face)"))
          .style({ "--face": `url("${options.picture}")` }),
    );

const PersonaPickerMessage = UiSchema.TaggedEnum({
  ClickedChip: {},
  ClosedPopover: {},
  UpdatedFilter: { text: Schema.String },
  PickedPersona: { avatar: Schema.String },
  SucceededLockPersona: {},
  FailedLockPersona: { reason: Schema.String },
});
type PersonaPickerMessage = typeof PersonaPickerMessage.Type;

class LockPersona extends Command.Service<LockPersona>()("chat/LockPersona", {
  args: { card: Schema.String, chat: Schema.String, avatar: Schema.String },
  success: PersonaPickerMessage,
  invalidates: () => [ChatsTag],
}) {
  static readonly layer = this.toLayer(
    Effect.gen(function* () {
      const taverne = yield* Taverne;
      return ({ card, chat, avatar }) =>
        withReason(taverne.lockChatPersona(card, chat, { payload: { avatar } })).pipe(
          Effect.match({
            onSuccess: () => PersonaPickerMessage.SucceededLockPersona(),
            onFailure: (reason) => PersonaPickerMessage.FailedLockPersona({ reason }),
          }),
        );
    }),
  );
}

const PersonaPickerModel = Schema.Struct({
  open: Schema.Boolean,
  filter: Schema.String,
  error: Schema.String,
});
type PersonaPickerModel = typeof PersonaPickerModel.Type;

const PersonaPickerDef = Html.component({
  name: "PersonaPicker",
  props: Schema.Struct({
    card: Schema.String,
    chat: Schema.String,
    locked: Schema.NullOr(Schema.String),
  }),
  model: PersonaPickerModel,
  message: PersonaPickerMessage,
  queries: { personas: { query: ListPersonas, args: () => ({}) } },
});

type H = Html.H<PersonaPickerMessage>;

const OptionRow = (h: H, persona: Personas_Shown, current: boolean, isDefault: boolean) => {
  const name = personaNameOf(persona);
  return h.button
    .class(
      cn(
        "flex w-full items-center gap-2.5 rounded-lg px-2 py-1.5 text-left transition-colors",
        current
          ? "bg-primary/15 text-foreground"
          : "text-foreground/90 hover:bg-accent hover:text-foreground",
      ),
    )
    .attrs({ type: "button", "aria-pressed": current ? "true" : "false" })
    .on("click", PersonaPickerMessage.PickedPersona({ avatar: persona.avatar }))
    .children(
      PersonaFace(h, {
        picture: personaThumbnailUrl(persona.avatar),
        name,
        className: "size-8 text-xs",
      }),
      h.div.class(cn("min-w-0 flex-1")).children(
        h.div.class(cn("flex items-center gap-1.5")).children(
          h.span.class(cn("truncate text-sm font-medium")).children(name),
          persona.title !== undefined &&
            persona.title !== "" &&
            h.span
              .class(
                cn(
                  "max-w-24 truncate rounded-full bg-muted px-1.5 py-px text-[10px] text-muted-foreground",
                ),
              )
              .children(persona.title),
          isDefault &&
            h.span
              .class(cn("shrink-0 text-primary"))
              .attr("title", "Default persona")
              .children(Icon(h, Star, "size-3 fill-current")),
        ),
        persona.description !== undefined &&
          persona.description !== "" &&
          h.p.class(cn("truncate text-xs text-muted-foreground")).children(persona.description),
      ),
      current && Icon(h, Check, "size-4 shrink-0 text-primary"),
    );
};

const PopoverList = (
  h: H,
  listed: Personas_Listed | undefined,
  filtered: ReadonlyArray<Personas_Shown>,
  current: Personas_Shown | undefined,
) => {
  if (listed === undefined) {
    return h.p.class(cn("p-2 text-xs text-muted-foreground")).children("Reading personas…");
  }
  if (listed.personas.length === 0) {
    return h.p.class(cn("p-2 text-xs text-muted-foreground")).children("No personas yet.");
  }
  if (filtered.length === 0) {
    return h.p.class(cn("p-2 text-xs text-muted-foreground")).children("No personas match.");
  }
  return filtered.map((persona) =>
    OptionRow(h, persona, persona.avatar === current?.avatar, listed.default === persona.avatar),
  );
};

const Popover = (
  h: H,
  listed: Personas_Listed | undefined,
  filtered: ReadonlyArray<Personas_Shown>,
  current: Personas_Shown | undefined,
  filter: string,
) =>
  h.div
    .class(
      cn(
        "fixed inset-x-0 bottom-0 z-30 flex max-h-[75dvh] flex-col rounded-t-2xl border-t border-border bg-popover p-3 pb-[max(1rem,env(safe-area-inset-bottom))] shadow-2xl shadow-black/60 backdrop-blur-xl sm:absolute sm:inset-x-auto sm:bottom-full sm:left-0 sm:z-20 sm:mb-2 sm:max-h-none sm:w-76 sm:max-w-[calc(100vw-2rem)] sm:rounded-xl sm:border sm:p-2",
      ),
    )
    .attr("aria-label", "Personas")
    .children(
      h.div
        .class(cn("mx-auto mb-2 h-1 w-9 shrink-0 rounded-full bg-border sm:hidden"))
        .attr("aria-hidden", "true"),
      (listed?.personas.length ?? 0) > 5 &&
        h.div.class(cn("relative mb-1.5")).children(
          Icon(
            h,
            Search,
            "pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground",
          ),
          h.input
            .class(
              cn(
                "h-10 w-full rounded-lg border border-border bg-input pr-2.5 pl-8 text-base outline-none placeholder:text-muted-foreground focus:border-primary/50 sm:h-8 sm:text-xs",
              ),
            )
            .attrs({
              type: "search",
              placeholder: "Filter personas…",
              "aria-label": "Filter personas",
            })
            .value(filter)
            .on("input", ({ value }) => PersonaPickerMessage.UpdatedFilter({ text: value })),
        ),
      h.div
        .class(cn("flex max-h-72 flex-col gap-0.5 overflow-y-auto sm:max-h-64"))
        .children(PopoverList(h, listed, filtered, current)),
      h.div.class(cn("mt-1.5 border-t border-border pt-1.5")).children(
        h.a
          .class(
            cn(
              "flex min-h-10 items-center gap-2 rounded-lg px-2 py-1.5 text-sm text-muted-foreground transition-colors hover:bg-accent hover:text-foreground sm:min-h-0 sm:text-xs",
            ),
          )
          .attr("href", AppRoute.print(AppRoute.Settings({ search: { section: "personas" } })))
          .children(Icon(h, Settings2, "size-3.5"), "Manage personas"),
      ),
    );

const view = PersonaPickerDef.fragment((h, model: PersonaPickerModel) => {
  const listed = AsyncResult.getOrElse(h.queries.personas, () => undefined);
  const personas = listed?.personas ?? [];
  const current = personaFor(listed, h.props.locked);
  const name = personaNameOf(current);
  const needle = model.filter.trim().toLowerCase();
  const filtered =
    needle === ""
      ? personas
      : personas.filter((persona) =>
          `${persona.name ?? ""} ${persona.title ?? ""} ${persona.description ?? ""}`
            .toLowerCase()
            .includes(needle),
        );
  return h.div
    .class(cn("relative flex min-w-0 flex-col gap-2"))
    .on("keydown", ({ key }) =>
      key === "Escape" ? PersonaPickerMessage.ClosedPopover() : undefined,
    )
    .children(
      h.button
        .class(
          cn(
            "flex h-9 min-w-0 max-w-full items-center gap-1.5 self-start rounded-full border border-border bg-glass pr-2.5 pl-1 text-xs text-muted-foreground transition-colors hover:border-primary/50 hover:text-foreground sm:h-8",
            model.open && "border-primary/50 text-foreground",
          ),
        )
        .attrs({
          type: "button",
          "aria-expanded": model.open ? "true" : "false",
          title: "Who you write as in this chat",
        })
        .on("click", PersonaPickerMessage.ClickedChip())
        .children(
          PersonaFace(h, {
            picture: current === undefined ? undefined : personaThumbnailUrl(current.avatar),
            name,
            className: "size-6 text-[10px]",
          }),
          h.span.class(cn("truncate font-medium text-foreground/90")).children(name),
          current?.title !== undefined &&
            current.title !== "" &&
            h.span
              .class(cn("hidden max-w-24 truncate text-muted-foreground sm:inline"))
              .children(`- ${current.title}`),
          Icon(
            h,
            ChevronDown,
            cn("size-3 shrink-0 transition-transform", model.open && "rotate-180"),
          ),
        ),
      model.error !== "" &&
        h.p.class(cn("text-xs text-destructive")).attr("role", "alert").children(model.error),
      model.open &&
        h.div
          .class(cn("fixed inset-0 z-20 bg-black/50 sm:z-10 sm:bg-transparent"))
          .on("click", PersonaPickerMessage.ClosedPopover()),
      model.open && Popover(h, listed, filtered, current, model.filter),
    );
});

/** The chip in the composer that shows who the user writes as, and locks a persona to this chat. */
export const PersonaPickerNoDeps = PersonaPickerDef.make({
  init: () => ({ open: false, filter: "", error: "" }),
  update: {
    ClickedChip: ($) => $.evolve({ open: (open) => !open, filter: "", error: "" }),
    ClosedPopover: ($) => $.evolve({ open: false, filter: "" }),
    UpdatedFilter: ($, { text }) => $.evolve({ filter: text }),
    PickedPersona: ($, { avatar }) =>
      $.evolve({ open: false, filter: "", error: "" }).run(
        LockPersona.make({ card: $.props.card, chat: $.props.chat, avatar }),
      ),
    SucceededLockPersona: ($) => $.evolve({ error: "" }),
    FailedLockPersona: ($, { reason }) => $.evolve({ error: reason }),
  },
  view,
});

export const PersonaPicker = PersonaPickerNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(ListPersonas.layer, LockPersona.layer).pipe(Layer.provide(Taverne.layer())),
  ),
);
