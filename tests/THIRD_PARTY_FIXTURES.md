# Third-Party Test Fixtures

The compatibility test fixtures and golden interoperability recordings listed
below are kept strictly under `tests/` for automated verification that `taverne`
reads, writes, and round-trips third-party file formats accurately.

**None of these files are compiled into, embedded in, or distributed with the
`taverne` library, server binary, container image, or frontend bundle.** Every
shipped asset under `src/` and `frontend/` is original, clean-room `taverne`
code licensed under `FSL-1.1-ALv2` (see `../LICENSE`).

## SillyTavern Interoperability Fixtures (`AGPL-3.0-only`)

The following test-only directories and files originate from
[SillyTavern](https://github.com/SillyTavern/SillyTavern) (v1.19.0) or were
recorded by running SillyTavern's own formatters as golden compatibility
baselines. They remain under their original GNU Affero General Public License,
Version 3 (`AGPL-3.0-only`) terms:

- `tests/presets/openai/` — SillyTavern chat completion preset fixture used to
  verify byte-exact JSON round-tripping and schema compatibility.
- `tests/presets/sysprompt/` — SillyTavern system prompt preset fixtures used
  for round-trip compatibility tests.
- `tests/presets/textgen/` — SillyTavern text completion preset fixtures used
  for round-trip compatibility tests.
- `tests/prompt/context/presets/` — SillyTavern context template preset
  fixtures.
- `tests/instruct/presets/` — SillyTavern instruct template preset fixtures.
- `tests/import/sillytavern/` — SillyTavern chat import format fixtures and
  golden converter outputs.
- `tests/quick_replies/Default.json` — SillyTavern quick-reply set fixture.
- `tests/store/settings/settings.json` — SillyTavern settings file fixture.
- `tests/store/chats/sillytavern/` — SillyTavern chat and group chat fixtures.
- `tests/prompt/build/chat_completion/golden/`,
  `tests/prompt/build/group/golden/`, `tests/prompt/context/golden/`,
  `tests/prompt/injection/golden/`, `tests/prompt/regex/golden/`, and
  `tests/prompt/text_completion/golden/` — golden prompt-assembly outputs and
  reference recording scripts derived from SillyTavern's prompt builders for
  interoperability regression testing.
