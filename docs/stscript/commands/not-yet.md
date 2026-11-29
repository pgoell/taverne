# Commands left out

Two groups, for two different reasons. A `later` command is worth having and
waits on a taverne feature that does not exist. A `skip` command is not planned
at all.

A script that calls one of these should fail with a message naming the command,
not fail silently and not fail the parse. A card from SillyTavern may well use
`/imagine`, and the rest of that card's script should still run.

## Later

Each row names what it waits on. Six of the seven `expression-*` commands wait
on expression sprites. `/expression-classify` needs an emotion classifier
instead.

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/caption` |  | Captions an image, with an optional prompt. | taverne makes no multimodal captioning call. |
| `/expression-classify` | `/classify` | Classifies the emotion of a text and returns a label. | taverne has no emotion classifier. |
| `/expression-fallback` |  | Reads or sets the global fallback expression. | taverne has no expression sprites. |
| `/expression-folder-override` | `/spriteoverride`, `/costume` | Overrides which sprite folder a character uses. | taverne has no expression sprites. |
| `/expression-last` | `/lastsprite` | Returns the expression a character was last set to. | taverne has no expression sprites. |
| `/expression-list` | `/expressions` | Lists the available expressions. | taverne has no expression sprites. |
| `/expression-set` | `/sprite`, `/emote` | Forces the current character's expression. | taverne has no expression sprites. |
| `/expression-upload` | `/uploadsprite` | Uploads a sprite from a URL under an expression label. | taverne has no expression sprites. |
| `/imagine` | `/sd`, `/img`, `/image` | Generates an image from a prompt and posts it to the chat. | taverne generates no images. |
| `/imagine-comfy-workflow` | `/icw` | Selects the ComfyUI workflow images are generated with. | taverne generates no images. |
| `/imagine-source` | `/sd-source`, `/img-source` | Reads or sets the image generation source. | taverne generates no images. |
| `/imagine-style` | `/sd-style`, `/img-style` | Reads or sets the image generation style. | taverne generates no images. |
| `/proxy` |  | Selects a proxy preset by name. | taverne keeps no proxy presets. A connection profile holds the target instead. |
| `/speak` | `/narrate`, `/tts` | Narrates a text in a character's voice. | taverne has no text to speech. |
| `/summarize` |  | Summarizes a text, or the current chat. | taverne keeps no chat summary. |
| `/tempchat` |  | Opens a temporary chat with the built-in Assistant. | taverne has neither temporary chats nor a built-in Assistant card. |
| `/translate` |  | Translates a text into a target language. | taverne has no translation provider. |
| `/yt-script` |  | Scrapes the transcript of a YouTube video. | taverne has no scrapers. |

## Skip

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/breakpoint` |  | Stops the script in the Quick Reply editor's step debugger. | The step debugger is SillyTavern's own editor feature. |
| `/bubble` | `/bubbles` | Sets the chat to bubble style. | One of SillyTavern's three chat styles, which taverne's frontend does not have. |
| `/extension-disable` |  | Disables an extension and reloads the page. | taverne loads no SillyTavern extensions. |
| `/extension-enable` |  | Enables an extension and reloads the page. | taverne loads no SillyTavern extensions. |
| `/extension-exists` | `/extension-installed` | Whether an extension is installed. | taverne loads no SillyTavern extensions. |
| `/extension-state` |  | Whether an extension is enabled. | taverne loads no SillyTavern extensions. |
| `/extension-toggle` |  | Toggles an extension and reloads the page. | taverne loads no SillyTavern extensions. |
| `/flat` | `/default` | Sets the chat to flat style. | One of SillyTavern's three chat styles, which taverne's frontend does not have. |
| `/movingui` |  | Activates a moving UI preset. | A SillyTavern layout with no counterpart in taverne's frontend. |
| `/panels` | `/togglepanels` | Toggles the UI panels on and off. | A SillyTavern layout with no counterpart in taverne's frontend. |
| `/qrset` |  | Deprecated name for the global Quick Reply set commands. | SillyTavern deprecated it in favour of `/qr-set`, `/qr-set-on` and `/qr-set-off`. |
| `/reload-page` |  | Reloads the page, dropping every command after it. | It exists to finish an extension toggle, which taverne has none of. |
| `/resetpanels` | `/resetui` | Resets the UI panels to their original places. | A SillyTavern layout with no counterpart in taverne's frontend. |
| `/secret-read` | `/secret-find`, `/secret-get` | Reads a provider key back by id. | taverne's key routes answer a masked hint and never the key. |
| `/single` | `/story` | Sets the chat to single document style, with no names or avatars. | One of SillyTavern's three chat styles, which taverne's frontend does not have. |
| `/vn` |  | Toggles visual novel mode. | A SillyTavern layout with no counterpart in taverne's frontend. |
