import { EditMessage } from "../../actions.ts";
import { drafted } from "../../extensions/caption/PictureRow.ts";
import {
  ChatPageDef,
  type ChatPageModel,
  occupied,
  type State,
  settledTarget,
  target,
} from "../../page/def.ts";
import type { Message, ChatPage as Page } from "../Message.ts";

const MOVED = "The chat changed while you were editing. Save again to apply your edit to it.";
const GONE =
  "The message you were editing was replaced or deleted. Your text is in the message box.";

const messageAt = (model: ChatPageModel, page: Page, index: number): Message | undefined => {
  const { earlier } = model;
  const from =
    earlier !== null && earlier.revision === page.revision && index < page.start ? earlier : page;
  return from.messages[index - from.start];
};

/** What tells one message from another that later sits at its index, whatever either now says. */
const stampOf = ({ name, is_user, send_date }: Message) =>
  JSON.stringify([name, is_user === true, send_date ?? null]);

export const clickedEdit = ChatPageDef.update("ClickedEdit", ($, { index, text }) => {
  const open = target($);
  if (open === undefined || occupied($, open.page)) return $.model;
  const message = messageAt($.model, open.page, index);
  if (message === undefined) return $.model;
  return $.evolve({
    editing: {
      index,
      text,
      chat: open.chat,
      revision: open.revision,
      stamp: stampOf(message),
      saving: false,
      refused: false,
    },
  });
});

export const updatedEdit = ChatPageDef.update("UpdatedEdit", ($, { text }) =>
  $.evolve({
    editing: (editing) => (editing === null || editing.saving ? editing : { ...editing, text }),
  }),
);

export const submittedEdit = ChatPageDef.update("SubmittedEdit", ($) => {
  const open = target($);
  const editing = $.model.editing;
  if (open === undefined || editing === null || editing.saving) return $.model;
  if (open.chat !== editing.chat) return $.evolve({ editing: null });
  return $.evolve({ editing: { ...editing, saving: true, refused: false }, notice: "" }).run(
    EditMessage.make({
      owner: open.owner,
      chat: editing.chat,
      revision: editing.revision,
      index: editing.index,
      text: editing.text,
    }),
  );
});

export const cancelledEdit = ChatPageDef.update("CancelledEdit", ($) =>
  $.evolve({ editing: (editing) => (editing?.saving ? editing : null) }),
);

export const succeededEdit = ChatPageDef.update("SucceededEdit", ($) =>
  $.evolve({ editing: null }),
);

/**
 * What the page now loaded does to an edit whose save failed. Once the chat
 * has moved on, the edit is pinned to its new revision so that saving again
 * can succeed, or its text goes to the composer when its message is gone.
 */
export const settledEdit = ($: State, editing = $.model.editing) => {
  const open = settledTarget($);
  if (
    editing === null ||
    !editing.refused ||
    open?.chat !== editing.chat ||
    open.revision === editing.revision
  )
    return {};
  const message = messageAt($.model, open.page, editing.index);
  if (message === undefined && editing.index < open.page.start) return {};
  return message !== undefined && stampOf(message) === editing.stamp
    ? { editing: { ...editing, revision: open.revision, refused: false }, notice: MOVED }
    : { editing: null, draft: drafted($.model.draft, editing.text), notice: GONE };
};

export const failedEdit = ChatPageDef.update("FailedEdit", ($, { reason }) => {
  const editing =
    $.model.editing === null ? null : { ...$.model.editing, saving: false, refused: true };
  return $.evolve({ editing, notice: reason, ...settledEdit($, editing) });
});
