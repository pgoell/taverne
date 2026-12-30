# Commands left out

Two groups, for two different reasons. A `later` command is worth having and
is not built yet. A `skip` command is not planned at all.

A script that calls one of these should fail with a message naming the command,
not fail silently and not fail the parse. A card from SillyTavern may well use
`/imagine-style`, and the rest of that card's script should still run.

## Later

Each row names what is missing.

| Command | Aliases | What it does | Why this group |
| --- | --- | --- | --- |
| `/autobg` | `/bgauto` | Picks a background for the chat by asking the model about the chat. | No script command sets a background yet, and no prompt asks the model to pick one. |
| `/bg` | `/background` | Sets the chat's background image. | The background route exists, but no script command calls it yet. |
| `/count` |  | Counts the tokens of the current chat. | The server counts tokens for the prompt, but no script command reads the count yet. |
| `/delchat` |  | Deletes the current chat. | The delete route exists, but no script command calls it yet. |
| `/expression-folder-override` | `/spriteoverride`, `/costume` | Overrides the sprite folder for the current character. | Sprite lookup does not read `extension_settings.expressionOverrides` yet. |
| `/expression-last` | `/lastsprite` | Returns the last displayed expression label. | Shown sprite state is not persisted on the server yet. |
| `/expression-set` | `/sprite`, `/emote` | Sets the displayed character expression sprite. | Client script effect routing to the Sprite component is not wired yet. |
| `/expression-upload` | `/uploadsprite` | Uploads a sprite from a URL under an expression label. | taverne does not fetch arbitrary sprite URLs from scripts. |
| `/flushinject` | `/flushinjects` | Removes one script injection, or every one. | The prompt builder has no script injections yet. |
| `/imagine-comfy-workflow` | `/icw` | Selects the ComfyUI workflow images are generated with. | taverne has no ComfyUI backend yet. |
| `/imagine-source` | `/sd-source`, `/img-source` | Reads or sets the image generation source. | taverne uses OpenRouter for image generation. |
| `/imagine-style` | `/sd-style`, `/img-style` | Reads or sets the image generation style. | taverne keeps no separate style presets. |
| `/inject` |  | Adds a text to the prompt at a position and depth, under an id. | The prompt builder has no script injections yet. |
| `/listinjects` |  | Lists the chat's script injections. | The prompt builder has no script injections yet. |
| `/lockbg` | `/bglock` | Locks the current background to this chat. | The background route exists, but no script command calls it yet. |
| `/newchat` |  | Starts a new chat with the current character. | The create route exists, but no script command calls it yet. |
| `/note` |  | Reads or sets the author's note for this chat. | The author's note route exists, but no script command calls it yet. |
| `/note-depth` | `/depth` | Reads or sets how deep in the chat the author's note sits. | The author's note route exists, but no script command calls it yet. |
| `/note-frequency` | `/freq`, `/note-freq` | Reads or sets how often the author's note is inserted. | The author's note route exists, but no script command calls it yet. |
| `/note-position` | `/pos`, `/note-pos` | Reads or sets where the author's note is inserted. | The author's note route exists, but no script command calls it yet. |
| `/note-role` |  | Reads or sets the role the author's note is inserted as. | The author's note route exists, but no script command calls it yet. |
| `/proxy` |  | Selects a proxy preset by name. | taverne keeps no proxy presets. A connection profile holds the target instead. |
| `/random` |  | Starts a new chat with a random character, optionally one with a given tag. | No script command creates a chat or opens another character yet. |
| `/speak` | `/narrate`, `/tts` | Reads text aloud with the configured TTS provider. | Client script effect routing to Speaker is not wired yet. |
| `/swipe` |  | Moves the last message to another of its swipes, or generates a new one. | The swipe route exists, but no script command calls it yet. |
| `/tempchat` |  | Opens a temporary chat with the built-in Assistant. | taverne has a dedicated Assistant page rather than temporary chats. |
| `/tokenizer` |  | Reads or sets the tokenizer. | taverne picks the tokenizer from the model name and has no setting for it. |
| `/tokens` |  | Counts the tokens of a text. | The server counts tokens for the prompt, but no script command reads the count yet. |
| `/trimtokens` |  | Cuts a text to a token limit, from either end. | The server counts tokens for the prompt, but no script command cuts a text by them yet. |
| `/unlockbg` | `/bgunlock` | Unlocks the chat's background. | The background route exists, but no script command calls it yet. |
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
