# Built-in extensions

SillyTavern 1.19.0 ships five extensions that call other services: image
generation (`stable-diffusion`), captioning (`caption`), speech (`tts`, plus
speech recognition), translation (`translate`) and character expressions
(`expressions`). This document says, for each, what taverne's server does, what
its frontend does, and which backends come first. Each has a follow-up issue.

The other built-in extensions have their own issues: vector storage and the
Data Bank (#55), summaries (`memory`, #56), Quick Replies and STscript (#57),
regex (#47, merged), attachments (#53, merged), connection profiles (#60) and
token counting (#21, merged). `gallery` and `assets` are not planned.

## Rules every extension follows

- **Settings live where SillyTavern keeps them**, in `settings.json` under
  `extension_settings.<name>` (`sd`, `caption`, `tts`, `translate`,
  `expressions`), with SillyTavern's key names and defaults. A user who moves
  between SillyTavern and taverne keeps their setup, and every device sees the
  same settings through the live change feed (`GET /api/events`). Each
  extension gets a typed `GET`/`PUT` settings route in the shape of
  `/api/vectors/settings`: the answer carries every key, a change only the keys
  it changes, unknown keys in the file are kept.
- **Results land in the chat file as SillyTavern writes them**: a translation
  in `extra.display_text`, a generated picture in `extra.media`, a caption in
  the message text. A chat stays readable by SillyTavern.
- **Keys stay on the server.** A backend that needs a key reads it from
  `secrets.json` under SillyTavern's secret name (`api_key_openrouter`,
  `deepl`, `libre`, `libre_url` ...). The browser never sees a key.
- **OpenRouter comes first** wherever a model does the work, because it is
  the provider taverne already talks to. Other providers follow #60.
- **Mobile first.** Every control works by touch at phone width: message
  actions sit in the message menu, composer actions in the composer's menu.

## Code layout

- `src/extensions/`: the logic of each extension that is neither a store nor a
  provider call: translation backends, the image prompt modes, expression
  labels and their classification prompt, the caption template. One folder or
  file per extension, `mod.rs` holds only `pub mod` lines.
- `src/provider/chat/openrouter/images.rs`: OpenRouter image generation.
- `src/store/characters/sprites.rs`: a character's expression sprites.
- `src/api/routes/provider/extensions/`: the routes, one file per extension,
  beside the vector storage routes, the other extension that reaches a service.
- `frontend/src/pages/settings/extensions/`: one settings panel per extension.
- `frontend/src/pages/chat/extensions/`: what each extension adds to the chat
  page (message actions, composer actions, the sprite).

## Translation (`translate`)

Issue #142.

**Server.** `POST /api/translate {text, to, from?}` translates with the
backend `extension_settings.translate.provider` names and returns `{text}`.
First backends: `google` (the keyless `translate.googleapis.com` endpoint
SillyTavern's `google-translate-api-x` calls), `libre` (LibreTranslate at a
URL in `libre_url`, optional key `libre`) and `deepl` (key `deepl`, `deepl_endpoint` free or
pro). Lingva, DeepLX, Bing, Yandex and OneRing follow if asked for.
`GET`/`PUT /api/translate/settings` read and change the settings, and
`GET /api/translate/keys`, `PUT`/`DELETE /api/translate/keys/{secret}` the
`deepl`, `libre` and `libre_url` secrets.
`POST`/`DELETE /api/characters/{card}/chats/{chat}/messages/{index}/translation`
write a message's translation to `extra.display_text` (and
`extra.reasoning_display_text`) and take it out again. A translation asked for
with `auto` is made only when `auto_mode` asks for one, so the mode is read in
one place and every device behaves the same.

**Frontend.** "Translate" in each message's menu translates it, and the same
action shows the original again. The chat page asks about each new reply, which
`auto_mode: responses` and `both` translate to `target_language`. With `inputs`
and `both`, the reply route translates what the user sends from
`target_language` to `internal_language` before it is saved, so the model reads
the translation, and keeps the original in `extra.display_text`. If the
translation fails, the text is sent as typed. Group chats do not translate what
the user sends. A settings panel picks provider, languages, mode and DeepL
endpoint, and stores the keys.

## Captioning (`caption`)

Issue #143.

**Server.** `POST /api/caption {url, prompt?, card?}` takes an attachment the
user uploaded (`/user/images/...`, from #53), sends it to
`extension_settings.caption.multimodal_model` on OpenRouter with the prompt
(`extension_settings.caption.prompt`, default "What's in this image?"), and
returns `{caption, text}`: the caption, and the message `template` makes of it
(default `[{{user}} sends {{char}} a picture that contains: {{caption}}]`), its
macros filled against the persona and, when given, the `card`. The model must
list `image` in its OpenRouter input modalities, else 400 with that reason.
SillyTavern's `local` and `extras` sources run inside its own process or a
separate server, so taverne offers `multimodal` only.
`GET`/`PUT /api/caption/settings` read and change the settings.

**Frontend.** The composer can attach a picture, which gets a "Caption" action;
with `auto_mode` on, the caption is made on upload. The message goes into the
draft, under anything already typed, so the composer is the review step that
`refine_mode` asks for, and the picture is sent with it in `extra.media`. This
lets a model that cannot see pictures still know what was sent.

## Expressions (`expressions`)

Issue #144.

**Server.** Sprites are files in the character's folder in SillyTavern's
layout, `characters/<name>/<label>.<ext>` and `<label>-<n>.<ext>` for
alternates. Routes: list a character's sprites, upload one (a picture or a
zip, as SillyTavern's `upload-zip`), delete one. Classification:
`POST /api/characters/{card}/chats/{chat}/expression {index?}` runs the
`llm` classifier: a quiet generation (#45) of the chat with
`extension_settings.expressions.llmPrompt` (SillyTavern's default, `{{labels}}`
filled with the labels the character has sprites for, else the 28 default
labels), and picks the first label the answer names, else
`fallback_expression`. `local` (a classifier model inside SillyTavern),
`extras` and `webllm` are not offered.

**Frontend.** After each reply the chat page asks for the expression and
shows the sprite beside the chat, large in the visual novel layout, over the
background. The character editor gets a sprites tab: upload, replace, delete,
custom labels (`extension_settings.expressions.custom`).

## Image generation (`sd`)

Issue #145.

**Server.** `src/provider/chat/openrouter/images.rs` asks an OpenRouter model whose
output modalities include `image` (`modalities: ["image"]`, `image_config.
aspect_ratio` from width and height), as SillyTavern's
`/api/openrouter/image/generate`. `GET /api/images/models` lists those models.
`POST /api/characters/{card}/chats/{chat}/image {mode, text?}` builds the
picture prompt and generates:

- `mode` is one of SillyTavern's generation modes and trigger words:
  free text (`text` is the prompt), `you` (the character), `face`, `me` (the
  user's persona), `scene` (the whole story so far), `last` (the last message)
  and `raw_last` (the last message's text as the prompt), `background`.
- Except for free text and `raw_last`, the prompt comes from a quiet
  generation (#45) with the mode's template from `extension_settings.sd.
  prompts` (SillyTavern's defaults), then `prompt_prefix`, the character's
  prefix and `negative_prompt` are applied as SillyTavern applies them.
- The picture is saved under `user/images/<character>/` (the #53 attachment
  store) and added to the chat as a message from the character, in
  SillyTavern's shape: `extra.media[0]` holds the picture with `title` (the
  prompt), `generation_type`, `negative` and `source: "generated"`, beside
  `media_display: "gallery"` and `inline_image: false`. A `background`
  picture becomes the chat background instead.

- `/imagine` (`/sd`, `/img`, `/image`) draws the same picture from a script,
  taking a trigger word or a free prompt and handing the picture's URL down
  the pipe.

**Frontend.** The composer menu gets "Draw a picture" with the modes, and the
picture shows inline in the message with its prompt behind a disclosure. A
settings panel picks model, size, prefixes and edits the templates. More
backends (ComfyUI, Automatic1111, NovelAI, Pollinations) follow if asked for.

## Speech (`tts` and speech recognition)

Issue #146.

**Server.** `GET`/`PUT /api/speech/settings` read and change
`extension_settings.tts`. `POST /api/speech {text, voice?}` returns audio from
the `OpenAI Compatible` provider: it calls the `/audio/speech` URL in
`provider_endpoint` with `model`, both under
`extension_settings.tts["OpenAI Compatible"]`. With no `voice`, it uses the
`[Default Voice]` entry of that provider's `voiceMap`, else `alloy`. The key
`api_key_openai` goes only to `https://api.openai.com`; any other server gets
`api_key_custom_openai_tts`. `OPENAI_API_KEY` and `CUSTOM_OPENAI_TTS_API_KEY`
override them. ElevenLabs follows if asked for.

**Frontend.** Text to speech with one of two providers: `System`, the browser's
`speechSynthesis`, or `OpenAI Compatible`, which plays the audio
`POST /api/speech` returns. "Speak" is in each message's menu, `auto_generation`
reads each new reply aloud, and `narrate_quoted_only`, `skip_codeblocks` and
`skip_tags` shape the text as SillyTavern does. Voices are mapped per character
in the provider's own `voiceMap`, such as
`extension_settings.tts.System.voiceMap`, the same key SillyTavern uses.
Speech recognition uses the browser's `SpeechRecognition`: a microphone button
in the composer types what the user says into the draft. The microphone and the `System` voices are hidden where the browser lacks the API.

## Order

1. Translation: smallest, server and frontend, no model.
2. Captioning: one OpenRouter call over the attachment store.
3. Expressions: sprites store, quiet classification, the sprite in the chat.
4. Image generation: OpenRouter images, prompt modes, saving to the chat.
5. Speech: the browser or an OpenAI-compatible server speaks, the browser
   listens, and the server keeps the settings.

They share nothing but `src/extensions/mod.rs`, `src/api/routes/provider/extensions/mod.rs`,
`openapi.json` and the generated client, so they are built in parallel, one
pull request each, rebased on whichever lands first.
