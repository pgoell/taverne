# taverne

Character chat server in Rust with an Effect UI frontend, reading and writing SillyTavern's cards, chats and macros.

## Setup

Needs [mise](https://mise.jdx.dev).

```sh
mise install      # python, rust, cargo-nextest, cargo-deny, cargo-machete, bun, lefthook, cocogitto, jq
mise run install  # git hooks + dependencies
mise run test     # nextest and doctests, vitest
mise run test:e2e # the built server and frontend in Chromium, against a fake provider (needs Node)
mise run lint     # rustfmt, clippy, cargo-deny, cargo-machete, biome, tsc, oxlint (lint:classes)
mise run fe:dev   # the frontend on Vite's dev server
```

`mise run fe:dev` proxies `/api` to the server at `TAVERNE_URL`, `http://127.0.0.1:8000` when it is unset.

`frontend/` is an [Effect UI](https://github.com/Effect-TS/ui) app. Effect UI is a preview and not on npm: `frontend/package.json` takes `@effect/ui` from a pkg.pr.new URL that ends in a commit SHA, and Dependabot does not update it. To add `@effect/ui-kit` or `@effect/ui-devtools`, use the same URL form and the same SHA.

The Claude Code hook in `.claude/settings.json` needs `jq` on `PATH` or in mise's global config (`mise use -g jq`): it reads no project's mise config, so the `jq` above does not serve it.

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org); the `commit-msg` hook checks them with cocogitto.

## The data folder

taverne works in a SillyTavern data folder and leaves an existing one as it is. `TAVERNE_DATA` names it, the folder SillyTavern's `dataRoot` points at, the one that holds `default-user`:

```sh
TAVERNE_DATA=~/SillyTavern/data cargo run
```

Unset, taverne reads `data` in the working directory, SillyTavern's own default. The folder has to be there: taverne prints the path it looked at and stops when it is not. Everything below it, `default-user` included, is made as taverne writes to it.

taverne serves the one user `default-user`, as SillyTavern does with accounts turned off.

taverne keeps an index of the cards and chats, for listing and searching them
without opening every file, at `_taverne/index.sqlite` in that folder, beside
`default-user` rather than in it. SillyTavern never reads it. The files stay the
truth: each query first reads again any file whose last change or length moved,
and deleting `_taverne` at any time only costs a rebuild on the next start.

To see what taverne makes of a real folder, check it:

```sh
mise run check:data ~/SillyTavern/data           # counts per kind and per failure
mise run check:data ~/SillyTavern/data --names   # and which files failed
```

The check reads every card, chat, world and preset, opens no file for writing, prints no file's content, and stops with a non-zero status when one of them fails.

## The server

`mise run dev` starts the API on a `dev-data` folder it makes in the working
directory. `cargo run` starts it on whatever `TAVERNE_DATA` names.

```sh
mise run dev                                  # 127.0.0.1:8000, data in ./dev-data
curl http://127.0.0.1:8000/api/health         # {"status":"ok"}
curl http://127.0.0.1:8000/api/openapi.json   # the OpenAPI 3.1 description
```

**Where it listens.** `TAVERNE_ADDR`, `127.0.0.1:8000` when it is unset or
empty. taverne serves one user and trusts no header for who is asking, so the
address is the whole of its access control: give it localhost or a container
network only, and put the reverse proxy that asks for the login in front of it.
In a container that means `TAVERNE_ADDR=0.0.0.0:8000` with the port published to
that proxy alone.

**Which names it answers to.** `localhost`, `127.0.0.1`, `[::1]`, the address
in `TAVERNE_ADDR` unless it is `0.0.0.0`, and the comma-separated host names in
`TAVERNE_HOSTS`. A request for any other name in `Host` answers 403 and leaves
a warning in the log, which keeps a DNS-rebinding page off a taverne on
localhost. Behind a reverse proxy, put the name it serves taverne under in
`TAVERNE_HOSTS`, such as `TAVERNE_HOSTS=taverne.example.com`. A write that
another site's page sends answers 403 too, whatever the name, and an upload
names its media type, such as `application/octet-stream`.

**Where it connects out to.** Self-hosted setups often talk to local endpoints
such as Ollama, vLLM, LM Studio, local TTS or LibreTranslate, so private and
loopback addresses are reachable by default. In cloud or shared deployments,
set `TAVERNE_BLOCK_PRIVATE_NET=true` (or `1`) to restrict outbound HTTP
requests (custom providers, text completion servers, embeddings, translation,
TTS, tool webhooks and card imports) to `http`/`https` public IP addresses,
validating literal hosts, DNS answers and up to five redirect hops against
private, loopback, link-local/IMDS, CGNAT and IPv4-mapped/NAT64 IPv6 ranges.
taverne then connects directly and ignores `HTTP_PROXY`, `HTTPS_PROXY` and
`ALL_PROXY`, because a proxy resolves the host itself and would get around that
check; without the setting those variables are honoured.

**Whether it serves the frontend.** `TAVERNE_WEB` names the folder of the built
frontend, the `frontend/dist` that `mise run fe:build` writes, and taverne then
serves it at every path that is not under `/api`. Unset or empty, taverne
serves the API alone. A folder with no `index.html` stops the start, with the
path it looked at.

```sh
mise run fe:build
TAVERNE_WEB=frontend/dist mise run dev        # the app at http://127.0.0.1:8000/
```

**Where it finds its data.** `TAVERNE_DATA`, as above. The server logs the user
folder it found as it starts, and stops with the path it looked at when the
folder is not there.

**Sole-writer mode.** `TAVERNE_NO_WATCH` (`1` or `true`, case-insensitive;
default off) disables filesystem watching for containerized or multi-tenant
deployments where only taverne writes to the data folder. In this mode taverne
uses no `inotify` watches or watcher thread, announces changes directly from its
own writes, renames and deletes, and skips directory scans in the SQLite index
until a card or chat is mutated through taverne. Leave it unset when sharing a
data folder with SillyTavern or editing files by hand.

**Where it finds its keys.** The API keys are the ones SillyTavern keeps, in
`secrets.json` in the user folder, `$TAVERNE_DATA/default-user/secrets.json`,
so a key set in either app is used by both. Each provider keeps several keys,
one of them in use: `PUT /api/keys/{provider}` adds one and makes it the one in
use, `PUT /api/keys/{provider}/{id}/active` switches back to another,
`DELETE /api/keys/{provider}/{id}` removes one, and `GET /api/keys` lists them
all. No answer carries a key back, only a hint such as `*******abc`.
`OPENROUTER_API_KEY` and `OPENAI_API_KEY`, when set, override the stored key of
their provider. The server reads the key on each request to the provider, so a
new key takes effect without a restart.

**Encrypting `secrets.json` at rest.** For cloud deployments where API keys
should not sit in plaintext on disk, set one of two environment variables
(keep the master key outside `TAVERNE_DATA`):

- `TAVERNE_SECRETS_KEY`: a 32-byte master key encoded as base64 (standard or
  URL-safe, with or without padding) or 64-character hex (for example,
  `openssl rand -base64 32`).
- `TAVERNE_SECRETS_KEY_FILE`: path to a file containing 32 raw bytes or trimmed
  base64/hex text (such as a Docker secret or systemd `LoadCredential`).

Setting both variables, or an invalid key, fails startup immediately. When
configured, taverne writes `secrets.json` with owner-only permissions (`0o600`
on Unix) as an XChaCha20-Poly1305 JSON envelope with a fresh random 192-bit
nonce on every save. An existing plaintext `secrets.json` still loads
seamlessly and is encrypted on the next save. When neither variable is set,
taverne reads and writes plaintext SillyTavern `secrets.json`, and refuses an
encrypted file with an error naming those variables.

**Resource quotas and abuse guards.** Every limit is optional and defaults to
the unrestricted self-hosted behaviour when its environment variable is unset
or empty (STscript runs still enforce their default 10,000-step cap unless
overridden). Any non-positive or non-integer value fails startup:

- `TAVERNE_MAX_DISK_BYTES`: maximum total size in bytes across `default-user`
  and `_taverne`. Writes through `DataDir` check the replacement delta when
  overwriting an existing file, stream with a bounded copy so oversized inputs
  cannot overshoot the cap, and answer `413` (`quota_exceeded`) when full.
  The vector storage and the Discover store in `_taverne` stop at 90 % of the
  cap with the same error, so that filling them leaves room to save chats. A
  workspace import is unpacked beside the files it replaces first, and is
  refused whole when the outcome would pass the cap.
- `TAVERNE_MAX_UPLOAD_BYTES`: caps individual HTTP upload bodies to
  `min(cap, route_default)` and caps card URL downloads in `/api/characters/import-url`,
  answering `413` (`payload_too_large`) when exceeded.
- `TAVERNE_MAX_CONCURRENT_REPLIES`: maximum simultaneous reply or script runs
  across all chats. Additional runs answer `429` (`too_many_requests`) while
  at capacity.
- `TAVERNE_MAX_VECTORS`: maximum total rows stored in `_taverne/vectors.sqlite`.
  Inserts that would pass the limit roll back atomically and report
  `quota_exceeded` (`413`).
- `TAVERNE_MAX_SCRIPT_STEPS`: maximum command steps executed by one STscript
  run across all closures and loops (default `10000`).
- `TAVERNE_SCRIPT_TIMEOUT_MS`: maximum active (non-suspended) execution time in
  milliseconds for one STscript run (unset = unlimited). Time spent waiting on
  interactive client prompts and external provider or outbound calls does not
  count against this budget.

**Connection profiles.** `/api/profiles` reads and writes SillyTavern's
connection manager profiles, each a provider, model, preset, templates and key
under one name. `POST /api/profiles/{id}/apply` switches to one, in the
settings both apps share, and `POST /api/profiles/capture` saves the
connection in use as a new profile.

Vector storage embeds through the source its settings name
(`GET /api/vectors/settings`): OpenRouter with the key above, OpenAI with
`OPENAI_API_KEY` or the stored `api_key_openai`, vLLM with the stored
`api_key_vllm`. The OpenAI key goes to `https://api.openai.com` alone: an
alternative endpoint set for the OpenAI source is asked without a key. The
embeddings live in `_taverne/vectors.sqlite`, which, like the index, can be
deleted at any time and is rebuilt on the next turn.

**What it logs.** `RUST_LOG` sets the level, `info` when it is unset. Each
request leaves one line with its method, path, status and how long it took. No
line carries a body, so nothing a card or a chat says reaches the log.

**How it stops.** SIGINT (Ctrl-C) or SIGTERM: it stops taking connections and
lets the answers already in flight finish.

`openapi.json` at the root of the repository is the document the server serves
at `/api/openapi.json` (except `info.version`, which a release build sets from
`TAVERNE_VERSION`), and the frontend is written against it. `mise run openapi`
writes it from the code, and a test fails when the file and the code disagree.

## The container image and releases

Trigger the **Release** workflow (`.github/workflows/release.yml`) from `master`
to compute the next version from conventional commits (or pick `patch`, `minor`,
or `major`), create the `vX.Y.Z` tag and GitHub Release with generated notes,
publish and attest the container image, and deploy the pinned digest to the VPS
over GitHub OIDC via `.github/workflows/deploy.yml`—no release PR or static
deploy key required. Pushing a `vX.Y.Z` tag directly also runs
`.github/workflows/image.yml` and deploys stable `X.Y.Z` releases. Trigger
**Deploy** (`.github/workflows/deploy.yml`) manually with an existing `X.Y.Z`
version (and optional `sha256:...` digest) to redeploy or roll back on the VPS.

Each release builds the image with the tag version baked into the binary's
`/api/openapi.json` (`TAVERNE_VERSION`) and OCI labels—so `Cargo.toml` stays at
`0.0.0-dev` with no version-bump PRs—checks `/api/health` (including via
`taverne healthcheck`, which powers the image's `HEALTHCHECK`),
`/api/openapi.json`, and the frontend, pushes
`ghcr.io/pgoell/taverne:X.Y.Z` plus `latest` for stable `X.Y.Z` tags
(prerelease tags like `vX.Y.Z-rc.1` do not move `latest` or trigger a VPS
deploy), and publishes a Sigstore-signed SLSA build provenance attestation
(`gh attestation verify oci://ghcr.io/pgoell/taverne@sha256:... --repo pgoell/taverne`).
A pull request that
touches the `Dockerfile`, the Rust build or the frontend builds and checks the
image without pushing.

GHCR makes a package private on its first push. Either set it public under the
package's settings, or log the server in once with a token that has
`read:packages`: `docker login ghcr.io -u pgoell`.

The image holds the server and the built frontend, on distroless with no shell,
as user `nonroot` (65532). It sets `TAVERNE_DATA=/data`, `TAVERNE_WEB=/web` and
`TAVERNE_ADDR=0.0.0.0:8000`;
the port is for the reverse proxy's network, never for the host's public
interface. A service in Compose (track `latest` for Watchtower, Komodo or
Portainer auto-updates, or pin `X.Y.Z`):

```yaml
services:
  taverne:
    image: ghcr.io/pgoell/taverne:latest
    restart: unless-stopped
    user: "1000:1000"
    environment:
      TAVERNE_HOSTS: taverne.example.com
    env_file: /srv/taverne/taverne.env
    volumes:
      - /srv/sillytavern/data:/data
    networks: [web]

networks:
  web:
    external: true
```

`user` is the owner of the data folder, so files taverne writes stay
readable to SillyTavern; leave it out for a fresh named volume, which the image
already gives to `nonroot`. `taverne.env` sits outside git and holds
`OPENROUTER_API_KEY=...`, or nothing when the key lives in `secrets.json`.
`RUST_LOG` goes there too. `TAVERNE_HOSTS` is the name the proxy serves
taverne under; without it every request through the proxy answers 403, and the
log says `TAVERNE_HOSTS`. A probe on the container itself, such as
`curl http://127.0.0.1:8000/api/health`, needs no entry.

**Rolling back.** Every release stays on ghcr.io under its version. Set
`image:` back to the version before, say `ghcr.io/pgoell/taverne:0.1.0`, and
run `docker compose up -d taverne`. The cards and chats are SillyTavern's format in
every version, and an index in `_taverne` from another version is thrown away
and rebuilt on start.

## Licence and credits

taverne is **Source-Available under the Functional Source License, Version 1.1,
Apache 2.0 Future License (`FSL-1.1-ALv2`)** (see `LICENSE`).

- **Free forever for personal and internal self-hosting:** you may inspect,
  modify, and run taverne for personal use, internal use, non-commercial
  education, and non-commercial research.
- **Commercial competing hosting is reserved:** making taverne available to
  others as a competing commercial product or hosted service is reserved for
  Taverne Cloud.
- **Automatic conversion to Apache-2.0:** two years after each version is made
  available, that version automatically and irrevocably converts to the Apache
  License, Version 2.0 (`Apache-2.0`).

taverne is a separate Rust + TypeScript project that is not affiliated with
[SillyTavern](https://github.com/SillyTavern/SillyTavern). It reads and writes
SillyTavern's character cards, chat files, presets, and macros, and doc
comments in the codebase cite SillyTavern's format and behaviour definitions
where taverne matches them for compatibility. The default prompts shipped in
`src/` are original to taverne.

Commits prior to the `FSL-1.1-ALv2` relicense remain under their original
`AGPL-3.0-only` license. Unshipped third-party compatibility test fixtures under
`tests/` are not compiled into the taverne binary and are documented in
`tests/THIRD_PARTY_FIXTURES.md`.
