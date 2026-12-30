import { Command, Component, Head, Router } from "@effect/ui";
import { Html } from "@effect/ui/html";
import { Layer, Option, Schema } from "effect";
import { AsyncResult } from "effect/reactivity";
import {
  Copy,
  Download,
  ImageUp,
  Maximize2,
  MessageCircle,
  Star,
  Trash2,
  WandSparkles,
} from "lucide";
import { pictureUrl, portraitUrl, Taverne } from "../../api/Taverne.ts";
import { Lightbox } from "../../components/lightbox/Lightbox.ts";
import { cn } from "../../components/ui/cn.ts";
import { glass } from "../../components/ui/glass.ts";
import { Icon } from "../../components/ui/Icon.ts";
import { input, Note, Panel, quietButton, saveButton } from "../../components/ui/Panel.ts";
import { Unsaved } from "../../components/unsaved/Unsaved.ts";
import { type CardData, ReadCard } from "../../queries/characters/ReadCard.ts";
import {
  type MediaPolicy,
  policyOf,
  ReadExternalMedia,
} from "../../queries/settings/media/ReadExternalMedia.ts";
import { ListCharacterWorlds } from "../../queries/worlds/ListCharacterWorlds.ts";
import { ListWorlds } from "../../queries/worlds/ListWorlds.ts";
import { AppRoute, assistantUrl, chatUrl } from "../../routes.ts";
import { Sprites } from "../chat/extensions/expressions/SpritesPanel.ts";
import { Prose, render } from "../chat/messages/prose/Prose.ts";
import {
  CharacterMessage,
  CreateCard,
  DeleteCard,
  DuplicateCard,
  ExtractCharacterWorld,
  ReplacePicture,
  SaveCard,
  SetCharacterWorlds,
} from "./actions.ts";
import {
  advanced,
  CharacterLorebooks,
  embeddedBookCount,
  Field,
  fieldOf,
  Greetings,
  notes,
  story,
  textOf,
  textsOf,
  WorldPicker,
  worldOf,
} from "./Fields.ts";
import { TagPicker } from "./TagPicker.ts";

const CharacterModel = Schema.Struct({
  draft: Schema.Record(Schema.String, Schema.Json),
  status: Schema.String,
  error: Schema.String,
  confirmingDelete: Schema.Boolean,
  picture: Schema.Number,
  viewing: Schema.Boolean,
});
type CharacterModel = typeof CharacterModel.Type;

const CharacterDef = Html.component({
  name: "CharacterPage",
  props: Schema.Struct({ card: Schema.NullOr(Schema.String) }),
  model: CharacterModel,
  message: CharacterMessage,
  queries: {
    card: {
      query: ReadCard,
      args: ({ props }) => (props.card === null ? undefined : { card: props.card }),
    },
    worlds: { query: ListWorlds, args: () => ({}) },
    extraWorlds: {
      query: ListCharacterWorlds,
      args: ({ props }) => (props.card === null ? undefined : { card: props.card }),
    },
    media: { query: ReadExternalMedia, args: () => ({}) },
  },
});

type H = Html.H<CharacterMessage>;

/** The creator notes as a chat shows them, over the box they are written in. */
export const CreatorNotes = (h: H, text: string, media: MediaPolicy) =>
  Panel(h, notes.label, "How the card's creator means it to be used. Markdown and HTML.").children(
    text.trim() !== "" &&
      Prose(
        h,
        render(text, media),
        "min-w-0 rounded-lg border border-border bg-background/40 px-4 py-3 text-sm",
      ),
    Field(h, { ...notes, label: "Source" }, text),
  );

const sideButton = cn(quietButton, "w-full justify-start");

const Portrait = (h: H, card: string | null, name: string, picture: number) => {
  const version = picture === 0 ? undefined : picture;
  return h.div
    .class(
      cn(
        "group/portrait relative mx-auto aspect-[2/3] w-48 overflow-hidden rounded-xl border border-border bg-black/30 shadow-2xl md:w-full",
      ),
    )
    .children(
      card !== null &&
        h.button
          .class(cn("absolute inset-0 cursor-zoom-in bg-cover bg-center bg-(image:--picture)"))
          .style({ "--picture": `url("${pictureUrl(card, version)}")` })
          .attrs({
            type: "button",
            "aria-label": `View full image of ${name || card}`,
            title: "View full image",
          })
          .on("click", CharacterMessage.ClickedPortrait()),
      card !== null &&
        h.span
          .class(
            cn(
              "pointer-events-none absolute top-3 right-3 flex size-8 items-center justify-center rounded-full bg-black/55 text-foreground opacity-0 transition-opacity group-hover/portrait:opacity-100",
            ),
          )
          .children(Icon(h, Maximize2, "size-4")),
      card === null
        ? h.p
            .class(
              cn(
                "absolute inset-0 flex items-center justify-center p-6 text-center text-sm text-muted-foreground",
              ),
            )
            .children("Add a picture once the character is created.")
        : h.label
            .class(
              cn(
                "absolute inset-x-3 bottom-3 flex cursor-pointer items-center justify-center gap-2 rounded-md bg-black/60 py-2 text-sm backdrop-blur transition-colors hover:bg-black/75",
              ),
            )
            .children(
              Icon(h, ImageUp, "size-4"),
              "Change picture",
              h.input
                .class(cn("sr-only"))
                .attrs({ type: "file", accept: "image/png,image/jpeg,image/webp,image/gif" })
                .value("")
                .on("change", ({ files }) => CharacterMessage.ChosePicture({ files })),
            ),
    );
};

const Side = (h: H, card: string | null, name: string, data: CardData, model: CharacterModel) => {
  const fav = (data.extensions as { fav?: unknown } | undefined)?.fav === true;
  return h.aside.class(cn("flex w-full shrink-0 flex-col gap-3 md:w-72")).children(
    Portrait(h, card, name, model.picture),
    card !== null &&
      h.div.class(cn("flex flex-col gap-0.5")).children(
        h.button
          .class(cn(sideButton, fav && "text-dialogue"))
          .attr("type", "button")
          .on("click", CharacterMessage.ClickedFavourite())
          .children(
            Icon(h, Star, cn("size-4", fav && "fill-current")),
            fav ? "Favourite" : "Add to favourites",
          ),
        h.a
          .class(sideButton)
          .attr("href", chatUrl(card))
          .children(Icon(h, MessageCircle, "size-4"), "Chat"),
        h.a
          .class(sideButton)
          .attr("href", assistantUrl(card))
          .children(Icon(h, WandSparkles, "size-4"), "Edit with the assistant"),
        h.a
          .class(sideButton)
          .attrs({
            href: `/api/characters/${encodeURIComponent(card)}/export`,
            download: `${card}.png`,
          })
          .children(Icon(h, Download, "size-4"), "Export card"),
        h.button
          .class(sideButton)
          .attr("type", "button")
          .on("click", CharacterMessage.ClickedDuplicate())
          .children(Icon(h, Copy, "size-4"), "Duplicate"),
        h.button
          .class(
            cn(sideButton, "hover:text-destructive", model.confirmingDelete && "text-destructive"),
          )
          .attr("type", "button")
          .on("click", CharacterMessage.ClickedDelete())
          .children(
            Icon(h, Trash2, "size-4"),
            model.confirmingDelete ? "Click again to delete" : "Delete character",
          ),
      ),
    card !== null && TagPicker(h, { key: card, props: { card } }),
  );
};

const tagsText = (value: unknown) => textsOf(value).join(", ");

const view = CharacterDef.fragment((h, model: CharacterModel) => {
  const card = h.props.card;
  const data = AsyncResult.getOrElse(h.queries.card, () => ({}) as CardData);
  const value = (key: string) => textOf(fieldOf(data, model.draft, key));
  const dirty = Object.keys(model.draft).length > 0;
  const name = value("name");
  return h.main.class(cn(glass, "flex min-w-0 flex-1 flex-col overflow-hidden")).children(
    h.header
      .class(
        cn("flex h-14 shrink-0 items-center gap-2 border-b border-border px-3 sm:gap-3 sm:px-5"),
      )
      .children(
        h.h1
          .class(cn("min-w-0 truncate font-serif text-lg"))
          .children(card === null ? "New character" : name || card),
        h.span.class(cn("flex-1")),
        Note(h, model.error, "error"),
        Note(h, model.status),
        dirty &&
          h.button
            .class(quietButton)
            .attr("type", "button")
            .on("click", CharacterMessage.ClickedDiscard())
            .children("Discard"),
        h.button
          .class(saveButton)
          .attr("type", "button")
          .disabled(card === null ? name.trim() === "" : !dirty)
          .on("click", CharacterMessage.ClickedSave())
          .children(card === null ? "Create character" : "Save"),
      ),
    AsyncResult.isFailure(h.queries.card) && Option.isNone(AsyncResult.value(h.queries.card))
      ? h.p
          .class(cn("m-auto text-destructive"))
          .attr("role", "alert")
          .children("This card could not be read.")
      : h.div.class(cn("flex-1 overflow-y-auto")).children(
          h.div.class(cn("mx-auto flex max-w-6xl flex-col gap-6 p-3 md:flex-row md:p-6")).children(
            Side(h, card, name, data, model),
            h.div.class(cn("flex min-w-0 flex-1 flex-col gap-4")).children(
              Panel(
                h,
                "Character",
                "The card's name, the name in chats and the tags the gallery filters by.",
              ).children(
                Field(h, { key: "name", label: "Name", hint: "", rows: 1 }, name),
                Field(
                  h,
                  {
                    key: "nickname",
                    label: "Name in chat",
                    hint: "What {{char}} becomes. Empty uses the name.",
                    rows: 1,
                  },
                  value("nickname"),
                ),
                h.label.class(cn("flex flex-col gap-1.5")).children(
                  h.span.class(cn("text-sm font-medium")).children("Tags"),
                  h.input
                    .class(input)
                    .attr("placeholder", "fantasy, slow burn, …")
                    .value(tagsText(fieldOf(data, model.draft, "tags")))
                    .on("input", ({ value }) => CharacterMessage.UpdatedTags({ text: value })),
                ),
                WorldPicker(
                  h,
                  AsyncResult.getOrElse(h.queries.worlds, () => undefined)?.names,
                  worldOf(data, model.draft),
                ),
                card !== null &&
                  CharacterLorebooks(h, {
                    names: AsyncResult.getOrElse(h.queries.worlds, () => undefined)?.names,
                    extra: AsyncResult.getOrElse(h.queries.extraWorlds, () => ({ names: [] }))
                      .names,
                    embeddedCount: embeddedBookCount(data),
                  }),
              ),
              CreatorNotes(
                h,
                value("creator_notes"),
                policyOf(
                  AsyncResult.getOrElse(h.queries.media, () => undefined),
                  card ?? undefined,
                ),
              ),
              Panel(h, "Story", "What the model reads about them on every reply.").children(
                ...story.map((field) => Field(h, field, value(field.key))),
              ),
              Greetings(
                h,
                value("first_mes"),
                textsOf(fieldOf(data, model.draft, "alternate_greetings")),
              ),
              card !== null && Sprites(h, { key: "sprites", props: { card } }),
              h.details
                .class(cn("group rounded-xl border border-border bg-glass-strong"))
                .children(
                  h.summary
                    .class(cn("cursor-pointer list-none px-5 py-4 font-semibold select-none"))
                    .children("Advanced"),
                  h.div
                    .class(cn("flex flex-col gap-4 px-5 pb-5"))
                    .children(...advanced.map((field) => Field(h, field, value(field.key)))),
                ),
            ),
          ),
        ),
    Unsaved(h, { props: { dirty } }),
    model.viewing &&
      card !== null &&
      Lightbox(h, {
        key: "lightbox",
        props: {
          items: [
            {
              src: pictureUrl(card, model.picture === 0 ? undefined : model.picture),
              preview: portraitUrl(card, model.picture === 0 ? undefined : model.picture),
              title: name || card,
              chatHref: chatUrl(card),
            },
          ],
          index: 0,
        },
        onEmit: (e) => (e._tag === "Closed" ? CharacterMessage.ClosedLightbox() : undefined),
      }),
  );
});

const greetingsOf = ($: {
  model: CharacterModel;
  queries: { card: AsyncResult.AsyncResult<CardData, string> };
}) =>
  textsOf(
    fieldOf(
      AsyncResult.getOrElse($.queries.card, () => ({}) as CardData),
      $.model.draft,
      "alternate_greetings",
    ),
  );

const openPage = (route: AppRoute) => Router.push(AppRoute, route).pipe(Command.asNoop);

/** The editor for one character's card, or for a new one when `card` is null. */
export const CharacterPageNoDeps = CharacterDef.make({
  init: () => ({
    draft: {},
    status: "",
    error: "",
    confirmingDelete: false,
    picture: 0,
    viewing: false,
  }),
  update: {
    UpdatedField: ($, { key, value }) =>
      $.evolve({ draft: (draft) => ({ ...draft, [key]: value }), status: "" }),
    UpdatedTags: ($, { text }) =>
      $.evolve({
        draft: (draft) => ({
          ...draft,
          tags: text
            .split(",")
            .map((tag) => tag.trim())
            .filter((tag) => tag !== ""),
        }),
        status: "",
      }),
    PickedWorld: ($, { name }) =>
      $.evolve({
        draft: (draft) => ({
          ...draft,
          extensions: { ...(draft.extensions as object | undefined), world: name },
        }),
        status: "",
      }),
    AddedExtraWorld: ($, { name }) => {
      const card = $.props.card;
      if (card === null) return $.model;
      const held: ReadonlyArray<string> = AsyncResult.getOrElse($.queries.extraWorlds, () => ({
        names: [],
      })).names;
      const names = held.includes(name) ? held : [...held, name];
      return $.evolve({ error: "", status: "" }).run(SetCharacterWorlds.make({ card, names }));
    },
    RemovedExtraWorld: ($, { name }) => {
      const card = $.props.card;
      if (card === null) return $.model;
      const held: ReadonlyArray<string> = AsyncResult.getOrElse($.queries.extraWorlds, () => ({
        names: [],
      })).names;
      const names = held.filter((other) => other !== name);
      return $.evolve({ error: "", status: "" }).run(SetCharacterWorlds.make({ card, names }));
    },
    ClickedExtractWorld: ($) => {
      const card = $.props.card;
      return card === null
        ? $.model
        : $.evolve({ error: "", status: "" }).run(ExtractCharacterWorld.make({ card }));
    },
    SucceededExtraWorlds: ($) => $.evolve({ status: "Updated lorebooks.", error: "" }),
    SucceededExtractWorld: ($, { world }) =>
      $.evolve({
        status: world === "" ? "Extracted lorebook." : `Extracted to "${world}".`,
        error: "",
      }),
    UpdatedGreeting: ($, { index, text }) =>
      $.evolve({
        draft: (draft) => ({
          ...draft,
          alternate_greetings: greetingsOf($).map((old, at) => (at === index ? text : old)),
        }),
      }),
    ClickedAddGreeting: ($) =>
      $.evolve({ draft: (draft) => ({ ...draft, alternate_greetings: [...greetingsOf($), ""] }) }),
    ClickedRemoveGreeting: ($, { index }) =>
      $.evolve({
        draft: (draft) => ({
          ...draft,
          alternate_greetings: greetingsOf($).filter((_, at) => at !== index),
        }),
      }),
    ClickedSave: ($) => {
      const card = $.props.card;
      const step = $.evolve({ status: "", error: "" });
      return card === null
        ? step.run(CreateCard.make({ data: $.model.draft }))
        : step.run(SaveCard.make({ card, fields: $.model.draft }));
    },
    ClickedDiscard: ($) => $.evolve({ draft: {}, status: "", error: "", confirmingDelete: false }),
    ClickedFavourite: ($) => {
      const card = $.props.card;
      const data = AsyncResult.getOrElse($.queries.card, () => ({}) as CardData);
      const fav = (data.extensions as { fav?: unknown } | undefined)?.fav === true;
      return card === null
        ? $.model
        : $.run(SaveCard.make({ card, fields: { extensions: { fav: !fav } } }));
    },
    ChosePicture: ($, { files }) => {
      const card = $.props.card;
      const file = files[0];
      return card === null || file === undefined
        ? $.model
        : $.evolve({ error: "" }).run(ReplacePicture.make({ card, file }));
    },
    ClickedPortrait: ($) => ($.props.card === null ? $.model : $.evolve({ viewing: true })),
    ClosedLightbox: ($) => $.evolve({ viewing: false }),
    ClickedDelete: ($) => {
      const card = $.props.card;
      if (card === null) return $.model;
      return $.model.confirmingDelete
        ? $.evolve({ confirmingDelete: false }).run(DeleteCard.make({ card }))
        : $.evolve({ confirmingDelete: true });
    },
    SucceededSave: ($, { fields }) =>
      $.evolve({
        draft: (draft) =>
          Object.fromEntries(
            Object.entries(draft).filter(
              ([key, value]) => JSON.stringify(value) !== JSON.stringify(fields[key]),
            ),
          ),
        status: "Saved.",
        error: "",
        confirmingDelete: false,
      }),
    SucceededPicture: ($) => $.evolve({ picture: Date.now(), status: "Picture changed." }),
    OpenedCard: ($, { card }) =>
      $.evolve({ draft: {} }).run(openPage(AppRoute.Character({ params: { card } }))),
    DeletedCard: ($) => $.run(openPage(AppRoute.Home())),
    ClickedDuplicate: ($) =>
      $.props.card === null
        ? $.model
        : $.evolve({ status: "", error: "", confirmingDelete: false }).run(
            DuplicateCard.make({ card: $.props.card }),
          ),
    FailedChange: ($, { reason }) => $.evolve({ error: reason, status: "" }),
  },
  head: ({ props }) => [Head.title(props.card ?? "New character")],
  view,
});

export const CharacterPage = CharacterPageNoDeps.pipe(
  Component.provide(
    Layer.mergeAll(
      ReadCard.layer,
      ListWorlds.layer,
      ListCharacterWorlds.layer,
      ReadExternalMedia.layer,
      SaveCard.layer,
      CreateCard.layer,
      ReplacePicture.layer,
      DeleteCard.layer,
      DuplicateCard.layer,
      SetCharacterWorlds.layer,
      ExtractCharacterWorld.layer,
    ).pipe(Layer.provide(Taverne.layer())),
  ),
);
