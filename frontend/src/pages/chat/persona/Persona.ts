import { Command, Component, UiSchema } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Effect, Layer, Predicate, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import { Check, ChevronDown } from "lucide";
import type { Personas_Listed, Personas_Shown } from "../../../api/generated.ts";
import { personaThumbnailUrl, Taverne, thumbnailUrl, withReason } from "../../../api/Taverne.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { ListPersonas } from "../../../queries/settings/ListPersonas.ts";
import { ChatsTag } from "../../../queries/tags.ts";
import type { Message } from "../messages/Message.ts";

/** The name shown for a user with no persona, as the server's `personas::user_name` ends. */
const NOBODY = "You";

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

/** What a persona is called: its name, else the picture file it is kept under. */
export const personaNameOf = (persona: Personas_Shown | undefined): string => {
  if (persona === undefined) return NOBODY;
  return persona.name !== undefined && persona.name !== "" ? persona.name : persona.avatar;
};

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
          .class(cn("absolute inset-0 bg-cover bg-center bg-(image:--face)"))
          .style({ "--face": `url("${options.picture}")` }),
    );

const PersonaPickerMessage = UiSchema.TaggedEnum({
  ClickedChip: {},
  PressedEscape: {},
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

const Option = (h: H, persona: Personas_Shown, current: boolean) =>
  h.button
    .class(
      cn(
        "flex min-w-0 items-center gap-2 rounded-full border px-2 py-1 text-xs transition-colors",
        current
          ? "border-primary/60 bg-primary/15 text-foreground"
          : "border-border text-muted-foreground hover:border-primary/40 hover:text-foreground",
      ),
    )
    .attrs({ type: "button", "aria-pressed": current ? "true" : "false" })
    .on("click", PersonaPickerMessage.PickedPersona({ avatar: persona.avatar }))
    .children(
      PersonaFace(h, {
        picture: personaThumbnailUrl(persona.avatar),
        name: personaNameOf(persona),
        className: "size-6 text-[10px]",
      }),
      h.span.class(cn("max-w-28 truncate")).children(personaNameOf(persona)),
      current && Icon(h, Check, "size-3 text-primary"),
    );

const view = PersonaPickerDef.fragment((h, model: PersonaPickerModel) => {
  const listed = AsyncResult.getOrElse(h.queries.personas, () => undefined);
  const current = personaFor(listed, h.props.locked);
  const name = personaNameOf(current);
  return h.div
    .class(cn("relative flex min-w-0 flex-col gap-2"))
    .on("keydown", ({ key }) =>
      key === "Escape" ? PersonaPickerMessage.PressedEscape() : undefined,
    )
    .children(
      h.button
        .class(
          cn(
            "flex h-8 min-w-0 max-w-full items-center gap-1.5 self-start rounded-full border border-border bg-glass pr-2 pl-1 text-xs text-muted-foreground transition-colors hover:border-primary/50 hover:text-foreground",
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
          h.span.class(cn("truncate")).children(name),
          Icon(h, ChevronDown, cn("size-3", model.open && "rotate-180")),
        ),
      model.error !== "" &&
        h.p.class(cn("text-xs text-destructive")).attr("role", "alert").children(model.error),
      model.open &&
        h.div
          .class(
            cn(
              "absolute bottom-full left-0 z-10 mb-2 flex max-h-44 w-max max-w-[min(22rem,80vw)] flex-wrap gap-1.5 overflow-y-auto rounded-xl border border-border bg-background/95 p-2 shadow-2xl shadow-black/60 backdrop-blur-xl",
            ),
          )
          .attr("aria-label", "Personas")
          .children(
            listed === undefined
              ? h.p.class(cn("text-xs text-muted-foreground")).children("Reading personas…")
              : listed.personas.length === 0
                ? h.p
                    .class(cn("text-xs text-muted-foreground"))
                    .children("No personas yet. Add one in the settings.")
                : h.div
                    .class(cn("flex flex-wrap gap-1.5"))
                    .children(
                      ...listed.personas.map((persona) =>
                        Option(h, persona, persona.avatar === current?.avatar),
                      ),
                    ),
          ),
    );
});

/** The chip in the composer that shows who the user writes as, and locks a persona to this chat. */
export const PersonaPickerNoDeps = PersonaPickerDef.make({
  init: () => ({ open: false, error: "" }),
  update: {
    ClickedChip: ($) => $.evolve({ open: (open) => !open, error: "" }),
    PressedEscape: ($) => $.evolve({ open: false }),
    PickedPersona: ($, { avatar }) =>
      $.evolve({ open: false, error: "" }).run(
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
