# Review guide

The CI reviewer reads this file, `.claude/CLAUDE.md` and the pull request
before it reads the diff. Keep it short: every line costs a review.

## What counts as a failure here

A user's cards and chats are years of their own writing, and taverne is a guest
in SillyTavern's folder. These are the ways a change does real harm:

- A card or a chat lost or garbled: a write that does not replace the file
  through `DataDir::write`, or a round trip that gives back bytes SillyTavern
  no longer reads.
- A write to a real data folder from a dev or a test run: a path that is not
  under the `DataDir` the run was given, or code that leans on the `./data`
  default where `TAVERNE_DATA` should say which folder.
- A provider key out of `Key`: anything that prints the secret instead of the
  `<redacted>` marker, puts it in an error or an answer, or hands it to the
  frontend.
- A prompt prefix that stops being cacheable: per-turn text (a clock or chance
  macro, a world info hit, the last swipe) moved into the story string, or the
  story string reordered, so every turn pays for the whole prompt again.
- A failure that quotes what a file holds: an error or a log line that repeats
  a card, a chat or a secret instead of saying what the file is not, as
  `check`'s `Reason` does.
- A doc that says what the code no longer does. `README.md`, `openapi.json` and
  this file are read as the truth.

## Checks by trigger

Bugs that got past review once, as rows. Check only the rows whose trigger this
diff matches.

<!-- Add a row when a bug gets past review: what in a diff should have raised
the question, what to check, and the pull request or incident it comes from.
Delete a row that no longer fires. For example:

- **Trigger**: the diff changes a stored format or a message type.
  **Check**: does data written before the change still load?
  **From**: #12 -->

## Security model

- **Who reaches it.** Whoever reaches `TAVERNE_ADDR`, `127.0.0.1:8000` unless
  it is set. There is no login and no header is trusted for who is asking:
  taverne serves the one user `default-user`, so the address it binds is the
  whole of its access control. A change that binds wider than localhost or a
  container network, or that reads who is asking out of a request, changes that
  model and has to say so in the pull request.
- **Which pages reach it.** `src/api/guard.rs`, around every route: a request
  for a `Host` outside the loopback names and `TAVERNE_HOSTS` answers 403, and
  so does a write whose `Sec-Fetch-Site` or `Origin` says another site's page
  sent it; a write sent untyped, as `text/plain`, a form or multipart answers
  400. A route or layer added outside `app::router`, or a CORS layer, changes
  that and has to say so in the pull request.
- **Where the key lives.** The one file that may hold the key is
  SillyTavern's `secrets.json` in the data folder, which
  `PUT /api/keys/openrouter` writes (`src/store/settings/secrets/mod.rs`) with
  `0o600` permissions on Unix; `OPENROUTER_API_KEY` in the environment
  overrides it (`Key::pick` in `src/provider/key.rs`). When
  `TAVERNE_SECRETS_KEY` or `TAVERNE_SECRETS_KEY_FILE` is set (kept outside
  `TAVERNE_DATA`), `SecretsCipher` (`src/store/settings/secrets/cipher.rs`)
  envelope-encrypts `secrets.json` at rest with XChaCha20-Poly1305 and a fresh
  192-bit nonce per save; its `Debug` and `Display` print `<redacted>` and its
  key bytes are zeroized on drop. Never the repository. The key routes answer
  at most `Key::hint`, never the key.
  `Key`'s `Debug` and `Display` print `<redacted>` and `Key::redact` scrubs
  provider text before it is logged, so neither a provider key nor the master
  key reaches any log line, error, answer or the frontend.
- **What it writes.** Every path comes from `DataDir`, which joins sanitized
  names under `<TAVERNE_DATA>/default-user`, so a name from a request cannot
  name a file elsewhere; a write fills a temp file and renames it over the old
  one. Nothing above the data folder is taverne's to touch.
- **What it logs.** One line per request with method, path, status and latency,
  and no body, so nothing a card or a chat says reaches the log.
- **What it accepts.** A single-user server on a trusted network, behind the
  reverse proxy that asks for the login, on a data folder the operator owns. A
  card or a lorebook can come from a stranger, so its bytes are hostile input:
  parsing says what the file is not and writes nothing, and a panic in a route
  answers `internal` with its reason kept to the log.
- **Where it connects out to.** Every outbound HTTP client builds through
  `src/provider/http/mod.rs`. Local endpoints stay reachable by default for
  self-hosted users; when `TAVERNE_BLOCK_PRIVATE_NET` is `1` or `true`,
  `Policy::PublicOnly` restricts schemes to `http`/`https`, rejects literal
  non-public IPs and `localhost`, validates DNS resolution through a custom
  `reqwest::dns::Resolve` returning only public `SocketAddr`s, and checks every
  redirect hop (max 5). It also calls `no_proxy()`, because a proxy named by
  `HTTP_PROXY` or `HTTPS_PROXY` would resolve the host itself and get around
  the resolver. Never introduce a raw `reqwest::Client` that bypasses
  it.

## Design

Look at how the change is built as well as whether it works. The lints see one
function or one file; they miss these. Each point must name what would show
it, so the author can check it:

- A shallow module: a new file, function or component whose body only passes
  calls on. Name the caller it should fold into.
- One task spread thin: name the files this one change touched that always
  change together, and the one they should become.
- A list written out twice: name every copy of the list (kinds of page,
  routes, settings) that must now be kept the same by hand.
- Code in the wrong home: name the module the feature lives in and why the
  code belongs there.
- A file cut at a line count to fit the size limit: name the commit that cut it.
- A rule of `.claude/CLAUDE.md` broken. Quote the rule.
- An explanation in the wrong place: a comment that restates the code, narrates
  the change or tells its history (name the line, and say whether to delete it
  or move its reason to the PR body), or a change the code does not explain
  whose PR body gives no excerpt and reason (name the change).

Taste with no rule behind it is not a finding.

## What not to flag

- Formatting and the rules the linters in `mise run lint` already enforce.
- A missing test where the PR body names the test that covers the line.
- A design point about code the diff does not touch.

## How to report

Only an Important finding becomes a thread on its line, and every thread must be
answered before the merge. Everything else goes in the summary, where the
author reads it and nothing waits on it: an agent fixes whatever it is told, so a
blocking design point costs a commit and a CI run whether it mattered or not.

- **Important**: a bug this diff brings in, a gap against the linked issue, or
  a test the PR body names that would pass with the change reverted.
  A thread on the file and line, naming the class of bug so the author fixes
  every place it occurs. Important findings come first: never leave one out to
  make room for anything else.
- **Design**: a point from the list above, with the change you would make. At
  most 3, in the summary.
- **Pre-existing**: a bug the base branch already has. In the summary, as a
  line the author can turn into an issue.
- **Nit**: worth a look, safe to ignore. In the summary.

Every finding names a file and a line in the diff; do not guess a file name.
