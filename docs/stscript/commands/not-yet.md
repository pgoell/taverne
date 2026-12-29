# Commands left out

Two groups, for two different reasons. A `later` command is worth having and
waits on a taverne feature that does not exist. A `skip` command is not planned
at all.

A script that calls one of these should fail with a message naming the command,
not fail silently and not fail the parse. A card from SillyTavern may well use
`/imagine-style`, and the rest of that card's script should still run.

## Later

Each row names what it waits on.

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/expression-folder-override` | `/spriteoverride`, `/costume` | Overrides the sprite folder for the current character. | Sprite lookup does not read `extension_settings.expressionOverrides` yet. |
| `/expression-last` | `/lastsprite` | Returns the last displayed expression label. | Shown sprite state is not persisted on the server yet. |
| `/expression-set` | `/sprite`, `/emote` | Sets the displayed character expression sprite. | Client script effect routing to the Sprite component is not wired yet. |
| `/expression-upload` | `/uploadsprite` | Uploads a sprite from a URL under an expression label. | taverne does not fetch arbitrary sprite URLs from scripts. |
| `/imagine-comfy-workflow` | `/icw` | Selects the ComfyUI workflow images are generated with. | taverne has no ComfyUI backend yet. |
| `/imagine-source` | `/sd-source`, `/img-source` | Reads or sets the image generation source. | taverne uses OpenRouter for image generation. |
| `/imagine-style` | `/sd-style`, `/img-style` | Reads or sets the image generation style. | taverne keeps no separate style presets. |
| `/proxy` |  | Selects a proxy preset by name. | taverne keeps no proxy presets. A connection profile holds the target instead. |
| `/speak` | `/narrate`, `/tts` | Reads text aloud with the configured TTS provider. | Client script effect routing to Speaker is not wired yet. |
| `/tempchat` |  | Opens a temporary chat with the built-in Assistant. | taverne has a dedicated Assistant page rather than temporary chats. |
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
