import type { Html } from "@effect/ui/html";
import { Schema } from "effect";
import { ChevronDown, ImageUp, Trash2, X } from "lucide";
import { personaPictureUrl, personaThumbnailUrl } from "../../../api/Taverne.ts";
import type { LightboxState } from "../../../components/lightbox/Lightbox.ts";
import { cn } from "../../../components/ui/cn.ts";
import { Icon } from "../../../components/ui/Icon.ts";
import { input, quietButton, saveButton } from "../../../components/ui/Panel.ts";

/** Draft fields while creating or editing a persona. */
export const Editing = Schema.Struct({
  avatar: Schema.NullOr(Schema.String),
  name: Schema.String,
  title: Schema.String,
  description: Schema.String,
  position: Schema.Number,
  depth: Schema.Number,
  role: Schema.Number,
  lorebook: Schema.String,
  file: Schema.NullOr(Schema.instanceOf(File)),
});
export type Editing = typeof Editing.Type;

export const blankEditing: Editing = {
  avatar: null,
  name: "",
  title: "",
  description: "",
  position: 0,
  depth: 2,
  role: 0,
  lorebook: "",
  file: null,
};

export type TextField = "name" | "title" | "description" | "lorebook";
export type NumberField = "position" | "depth" | "role";

const positions: ReadonlyArray<{ readonly value: number; readonly label: string }> = [
  { value: 0, label: "In prompt (default)" },
  { value: 2, label: "Top of author's note" },
  { value: 3, label: "Bottom of author's note" },
  { value: 4, label: "At chat depth" },
  { value: 9, label: "Do not send" },
];

const roles: ReadonlyArray<{ readonly value: number; readonly label: string }> = [
  { value: 0, label: "System" },
  { value: 1, label: "User" },
  { value: 2, label: "Assistant" },
];

export interface EditorHandlers<M> {
  readonly onField: (field: TextField, value: string) => M;
  readonly onNumber: (field: NumberField, value: number) => M;
  readonly onNewPicture: (files: ReadonlyArray<File>) => M;
  readonly onReplacePicture: (avatar: string, files: ReadonlyArray<File>) => M;
  readonly onInspect: (state: LightboxState) => M;
  readonly onDelete: (avatar: string) => M;
  readonly onCancel: M;
  readonly onSubmit: M;
}

const PictureRow = <M>(
  h: Html.H<M>,
  editing: Editing,
  version: number | undefined,
  handlers: EditorHandlers<M>,
) =>
  h.div.class(cn("flex flex-wrap items-center gap-3")).children(
    editing.avatar !== null &&
      h.button
        .class(
          cn(
            "relative flex size-11 shrink-0 cursor-zoom-in items-center justify-center overflow-hidden rounded-full bg-primary/20 text-sm font-semibold ring-2 ring-border transition hover:ring-primary/60",
          ),
        )
        .attrs({ type: "button", title: "View full picture" })
        .on(
          "click",
          handlers.onInspect({
            items: [
              {
                src: personaPictureUrl(editing.avatar, version),
                preview: personaThumbnailUrl(editing.avatar, version),
                title: editing.name || editing.avatar,
                ...(editing.title === "" ? {} : { subtitle: editing.title }),
              },
            ],
            index: 0,
          }),
        )
        .children(
          (editing.name || "?").charAt(0).toUpperCase(),
          h.div.class(cn("absolute inset-0 bg-cover bg-top bg-(image:--picture)")).style({
            "--picture": `url("${personaThumbnailUrl(editing.avatar, version)}")`,
          }),
        ),
    h.label
      .class(
        cn(quietButton, "h-9 max-w-full cursor-pointer border border-border px-3 text-xs sm:h-8"),
      )
      .children(
        Icon(h, ImageUp, "size-3.5 shrink-0"),
        h.span
          .class(cn("truncate"))
          .children(
            editing.avatar === null
              ? editing.file === null
                ? "Add picture (optional)"
                : `Selected: ${editing.file.name}`
              : "Change picture",
          ),
        h.input
          .class(cn("sr-only"))
          .attrs({
            type: "file",
            accept: "image/png,image/jpeg,image/webp,image/gif",
          })
          .value("")
          .on("change", ({ files }) =>
            editing.avatar === null
              ? handlers.onNewPicture(files)
              : handlers.onReplacePicture(editing.avatar, files),
          ),
      ),
  );

const AdvancedFields = <M>(
  h: Html.H<M>,
  editing: Editing,
  worlds: ReadonlyArray<string>,
  handlers: EditorHandlers<M>,
) =>
  h.details.class(cn("group/adv rounded-lg border border-border bg-black/15 px-3 py-2")).children(
    h.summary
      .class(
        cn(
          "flex min-h-9 cursor-pointer list-none items-center justify-between text-xs font-medium text-muted-foreground select-none sm:min-h-0 [&::-webkit-details-marker]:hidden",
        ),
      )
      .children(
        "Prompt placement & lorebook",
        Icon(h, ChevronDown, "size-4 transition-transform group-open/adv:rotate-180"),
      ),
    h.div.class(cn("mt-3 grid gap-3 sm:grid-cols-2")).children(
      h.label.class(cn("flex flex-col gap-1")).children(
        h.span.class(cn("text-xs text-muted-foreground")).children("Description placement"),
        h.select
          .class(cn(input, "px-2 sm:h-8 sm:text-xs"))
          .value(String(editing.position))
          .on("change", ({ value }) => handlers.onNumber("position", Number(value)))
          .children(
            ...positions.map((option) =>
              h.option.attr("value", String(option.value)).children(option.label),
            ),
          ),
      ),
      h.label.class(cn("flex flex-col gap-1")).children(
        h.span.class(cn("text-xs text-muted-foreground")).children("Persona lorebook"),
        h.select
          .class(cn(input, "px-2 sm:h-8 sm:text-xs"))
          .value(editing.lorebook)
          .on("change", ({ value }) => handlers.onField("lorebook", value))
          .children(
            h.option.attr("value", "").children("None"),
            ...(editing.lorebook !== "" && !worlds.includes(editing.lorebook)
              ? [h.option.attr("value", editing.lorebook).children(`${editing.lorebook} (missing)`)]
              : []),
            ...worlds.map((name) => h.option.attr("value", name).children(name)),
          ),
      ),
      editing.position === 4 &&
        h.label.class(cn("flex flex-col gap-1")).children(
          h.span.class(cn("text-xs text-muted-foreground")).children("Depth"),
          h.input
            .class(cn(input, "sm:h-8 sm:text-xs"))
            .attrs({ type: "number", inputmode: "numeric", min: "0", max: "999" })
            .value(String(editing.depth))
            .on("input", ({ value }) =>
              handlers.onNumber("depth", Number.isNaN(Number(value)) ? 2 : Number(value)),
            ),
        ),
      editing.position === 4 &&
        h.label.class(cn("flex flex-col gap-1")).children(
          h.span.class(cn("text-xs text-muted-foreground")).children("Role"),
          h.select
            .class(cn(input, "px-2 sm:h-8 sm:text-xs"))
            .value(String(editing.role))
            .on("change", ({ value }) => handlers.onNumber("role", Number(value)))
            .children(
              ...roles.map((option) =>
                h.option.attr("value", String(option.value)).children(option.label),
              ),
            ),
        ),
    ),
  );

/** Full-width form for creating or editing a persona. */
export const PersonaEditor = <M>(
  h: Html.H<M>,
  options: {
    readonly editing: Editing;
    readonly worlds: ReadonlyArray<string>;
    readonly confirmDelete: boolean;
    readonly version: number | undefined;
    readonly handlers: EditorHandlers<M>;
  },
) => {
  const { editing, worlds, confirmDelete, version, handlers } = options;
  return h.form
    .class(cn("flex flex-col gap-3.5 rounded-xl border border-primary/35 bg-black/25 p-4"))
    .on("submit", handlers.onSubmit)
    .children(
      h.div.class(cn("flex items-center justify-between gap-2")).children(
        h.h3
          .class(cn("min-w-0 truncate font-semibold"))
          .children(
            editing.avatar === null ? "New persona" : `Edit ${editing.name || editing.avatar}`,
          ),
        h.button
          .class(cn(quietButton, "size-9 justify-center p-0 sm:size-8"))
          .attrs({ type: "button", "aria-label": "Close editor" })
          .on("click", handlers.onCancel)
          .children(Icon(h, X, "size-4")),
      ),
      h.div.class(cn("grid gap-3 sm:grid-cols-2")).children(
        h.label.class(cn("flex flex-col gap-1")).children(
          h.span.class(cn("text-xs font-medium text-muted-foreground")).children("Name"),
          h.input
            .class(input)
            .attrs({ "aria-label": "Name", placeholder: "Name used for {{user}}" })
            .value(editing.name)
            .on("input", ({ value }) => handlers.onField("name", value)),
        ),
        h.label.class(cn("flex flex-col gap-1")).children(
          h.span
            .class(cn("text-xs font-medium text-muted-foreground"))
            .children("Label (optional)"),
          h.input
            .class(input)
            .attrs({
              "aria-label": "Label",
              placeholder: "e.g. Modern AU, Fantasy (helps tell same-name personas apart)",
            })
            .value(editing.title)
            .on("input", ({ value }) => handlers.onField("title", value)),
        ),
      ),
      h.label.class(cn("flex flex-col gap-1")).children(
        h.span.class(cn("text-xs font-medium text-muted-foreground")).children("Description"),
        h.textarea
          .class(cn(input, "h-auto min-h-28 py-2 leading-6"))
          .attrs({
            "aria-label": "Description",
            placeholder: "Who you are in the story: {{user}} in prompts reads this.",
            rows: "5",
          })
          .value(editing.description)
          .on("input", ({ value }) => handlers.onField("description", value)),
      ),
      PictureRow(h, editing, version, handlers),
      AdvancedFields(h, editing, worlds, handlers),
      h.div.class(cn("flex flex-wrap items-center gap-2 pt-1")).children(
        editing.avatar !== null &&
          h.button
            .class(
              cn(
                quietButton,
                "hover:text-destructive",
                confirmDelete && "bg-destructive/15 text-destructive",
              ),
            )
            .attr("type", "button")
            .on("click", handlers.onDelete(editing.avatar))
            .children(
              Icon(h, Trash2, "size-4"),
              confirmDelete ? "Click again to delete" : "Delete",
            ),
        h.div.class(cn("ml-auto flex items-center gap-2")).children(
          h.button
            .class(quietButton)
            .attr("type", "button")
            .on("click", handlers.onCancel)
            .children("Cancel"),
          h.button
            .class(saveButton)
            .attr("type", "submit")
            .disabled(editing.name.trim() === "")
            .children("Save persona"),
        ),
      ),
    );
};
