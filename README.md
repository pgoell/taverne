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

## Licence and credits

taverne is licensed under the GNU Affero General Public License, version 3 (see `LICENSE`).

It reads and writes the character cards, chat files and macros of [SillyTavern](https://github.com/SillyTavern/SillyTavern), and its handling of them follows SillyTavern's source, which is under the same licence. taverne is a separate project and not part of SillyTavern.
