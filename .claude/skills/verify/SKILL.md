---
name: verify
description: Run a change in the real taverne and keep evidence that it works. Use before every commit that changes behaviour and before opening a pull request.
---

# Verify a change

Passing tests are not this. To verify is to run what you changed the way its user will, and to keep what you saw.

One run is one command. It does Launch, Doctor, Drive and Cleanup below and writes the evidence:

```sh
.claude/skills/verify/run
```

A run whose dev profile is already built takes under a second. From an empty `target/` the build is the whole of the cost, 33 seconds on four cores and longer on a smaller machine, so build before you time a run.

The script drives the flows that must always work. A change of your own needs its own flow on top: drive it by hand with the sections below, and add it to the script once it has to hold for every later change.

## Launch

The script builds the dev profile and starts the binary on a scratch data folder it makes empty:

```sh
cargo build
TAVERNE_DATA=verify-out/data TAVERNE_ADDR=127.0.0.1:0 ./target/debug/taverne
```

It is up when the first log line on stderr reads `taverne is listening addr=127.0.0.1:<port> data=verify-out/data/default-user`. That line is the only place the port is written, so read the address from it.

**Dev data only.** `TAVERNE_DATA` is always set and always `verify-out/data`. Unset, taverne reads `./data`, which on a contributor's machine can be a real SillyTavern folder. Never point a verify run at `~/SillyTavern/data`, at `$TAVERNE_DATA` as you found it, or at any folder you did not make yourself. Port 0 keeps the run off `mise run dev`'s 8000, so a run cannot answer for someone else's server or take its port.

By hand, `mise run dev` is the same server on `dev-data` and `127.0.0.1:8000`.

## Doctor

Read-only, and worth running first whenever an instance looks odd:

```sh
curl -sS http://127.0.0.1:<port>/api/health          # {"status":"ok"}
curl -sS http://127.0.0.1:<port>/api/openapi.json | cmp - openapi.json
```

The instance is worth driving when health answers `{"status":"ok"}`, the document it serves is the `openapi.json` of this checkout, and the log line names `verify-out/data/default-user`. A different data folder in that line means the instance is not ours: stop and do not drive it.

## Drive

Reach the change the way its user does. The frontend and every client speak HTTP to `/api/*`, so a flow is a request over the socket, not a call into the library. `cargo nextest run` already covers the in-process router; a verify run has to prove the built binary, its data folder and its signals.

The flows that must always work, each one line of the report:

- `GET /api/health` answers 200 and `{"status":"ok"}`.
- `GET /api/openapi.json` answers 200 with the `openapi.json` of this checkout, byte for byte. A mismatch means `mise run openapi` was not run.
- `GET /api/no-such-route` answers 404 and the one failure shape, `{"error":{"code":"not_found","message":...}}`.
- On the empty scratch folder, the first run writes `settings.json` and SillyTavern's shipped `Default` chat completion preset before it logs that it listens, and `GET /api/presets/chat-completion` answers `{"names":["Default"],"active":"Default"}`.
- The data folder holds the same files after the drive as before it. Nothing but a route the user asked for may write there.
- SIGTERM stops the server with exit 0 and the log line `taverne stopped`.

When your change touches a card, a chat, a world or a preset reader, drive a real folder too:

- `mise run check:data <folder>` reads every card, chat, world and preset of a
  SillyTavern data folder and writes nothing; it prints a count per kind and
  per failure reason, and fails when a file fails. Point it at a copy of a real
  folder, and add `--names` to see which files failed. It builds the release
  profile, so the first one of these is slow.

## Phone width

When your change touches the frontend, also run:

```sh
.claude/skills/verify/phone
```

It builds taverne and the frontend, seeds a scratch folder with a character whose name does not break and a chat of wide replies (a drawn phone, a call screen, a grid, a table, code), opens the chat at an S22 Ultra's 384 CSS px in Playwright's Chromium, and fails when the page, the chat, its header, the message column or a message header is wider than the screen, or when the empty message box can scroll; once with the composer's tray shut and once open. It writes `verify-out/phone.txt` and `verify-out/phone.png`; put both under Testing.

## Evidence

`verify-out/report.txt` is the block to paste under Testing in the pull request. It carries no port and no timestamp, so three runs of the same tree give the same bytes and a diff of two runs shows a real change. `verify-out/server.log` holds the run's log lines, the port and the timings among them.

Add to the block whatever the flow of your own change showed: the request you sent, the status and body that came back, and the file or row it left behind. A screenshot for a frontend change.

Never paste a provider key, a `secrets.json` or the content of someone's card or chat. The request log carries no body on purpose; keep it that way.

## Cleanup

The run stops the server it started, by the process id it holds and never by name, and it stops it on a failure too. Then it removes `verify-out/data` and leaves `verify-out/report.txt` and `verify-out/server.log`.

- A failed run leaves the data folder for you to look at. `rm -rf verify-out/data` when you are done; the next run would empty it anyway.
- If the script itself was killed, read the port from `verify-out/server.log`, find its owner with `lsof -ti tcp:<port> -sTCP:LISTEN`, and kill that process id. Never `pkill taverne`: another taverne on this machine is somebody else's.

## Rules

- Drive the flow your change touches, and the flows that must always work.
- When a check still fails after three attempts at a fix, stop and ask a person. Say what you tried.
- Never make a check pass by skipping it, running it again or adding a sleep. Fix the cause of a flaky check, or delete the check and write down why.
