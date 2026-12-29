# taverne

Character chat server in Rust with an Effect UI frontend, reading and writing SillyTavern's cards, chats and macros.

## Setup

Needs [mise](https://mise.jdx.dev).

```sh
mise install      # rust, cargo-nextest, cargo-deny, cargo-machete, bun, lefthook, cocogitto, jq
mise run install  # git hooks + dependencies
mise run test     # nextest and doctests, vitest
mise run lint     # rustfmt, clippy, cargo-deny, cargo-machete, biome, tsc
mise run fe:dev   # the frontend on Vite's dev server
```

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

**Connection profiles.** `/api/profiles` reads and writes SillyTavern's
connection manager profiles, each a provider, model, preset, templates and key
under one name. `POST /api/profiles/{id}/apply` switches to one, in the
settings both apps share, and `POST /api/profiles/capture` saves the
connection in use as a new profile.

Vector storage embeds through the source its settings name
(`GET /api/vectors/settings`): OpenRouter with the key above, OpenAI with
`OPENAI_API_KEY` or the stored `api_key_openai`, vLLM with the stored
`api_key_vllm`. The embeddings live in `_taverne/vectors.sqlite`, which, like
the index, can be deleted at any time and is rebuilt on the next turn.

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
and publish the container image—no release PR required. Pushing a `vX.Y.Z` tag
directly also runs `.github/workflows/image.yml`.

Each release builds the image with the tag version baked into the binary's
`/api/openapi.json` (`TAVERNE_VERSION`) and OCI labels—so `Cargo.toml` stays at
`0.0.0-dev` with no version-bump PRs—checks that it answers `/api/health`,
`/api/openapi.json`, and serves the frontend, and pushes
`ghcr.io/pgoell/taverne:X.Y.Z` plus `latest` for stable `X.Y.Z` tags
(prerelease tags like `vX.Y.Z-rc.1` do not move `latest`). A pull request that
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

taverne is licensed under the GNU Affero General Public License, version 3 (see `LICENSE`).

It reads and writes the character cards, chat files and macros of [SillyTavern](https://github.com/SillyTavern/SillyTavern), and its handling of them follows SillyTavern's source, which is under the same licence. taverne is a separate project and not part of SillyTavern.
