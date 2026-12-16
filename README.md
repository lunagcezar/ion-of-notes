# ion-of-notes

<p align="center">
  <img src="docs/assets/app.png" alt="ion-of-notes main screen" width="100%" />
</p>

A self-hosted, local-first workspace for notes, pages and databases. Built
independently in Rust with **eframe/egui** for the desktop window and
**Axum/Tokio/Tower** for the optional HTTP/WebSocket server.

The desktop is local-first and works without a server. The same workspace
contract is also exposed over a loopback API, with accounts, sessions, SQLite
persistence, a versioned change feed, WebSocket CRDT sync and signed webhooks.

Everything is written in English and built spec-first (`spec/`) and test-first
(`cargo test`). The documentation hub is [`docs/index.md`](docs/index.md).

> **AI-assisted and independent project.** This repository was built with
> substantial AI assistance and is not affiliated with Notion Labs, Inc. Review
> and test it before production use. See
> [Provenance and disclaimers](#provenance-and-disclaimers) and the full
> [`DISCLAIMER.md`](DISCLAIMER.md).

## Features

### Desktop workspace

- Page tree, favorites, tabs, breadcrumbs, navigation history and quick search
  (`Ctrl+K`).
- Block editor: headings, paragraphs, bullets, numbered lists, to-dos, quotes,
  callouts, code, dividers, tables, toggles, child pages, column lists and
  unsupported-block placeholders.
- Drag-to-reorder, block handles, slash menu, markdown shortcuts, undo/redo,
  multi-block selection and table row actions.
- Page actions: icons, cover-style callouts, lock, archive, table of contents,
  discussions and inline-comment preferences.
- Library table/board views, filters, sharing dialog, Inbox, version history
  (newest 50 snapshots per page) and export tree.
- Light/dark themes, full-width and small-text modes, zoom, page icons and
  starter templates.
- Localization: English, Brazilian Portuguese and Esperanto for core UI copy.
- Local, multilingual [spell checking](#set-up-spell-checking) with Spellbook
  and user-provided Hunspell dictionaries.
- Screenshot mode for reproducible visual checks.

### Collaboration and sharing

- Accounts, roles (owner/member/guest), sharing grants and a people directory.
- Versioned sync log and page snapshots.
- Page and block comments with attachments (up to three) and display names.
- Export to a Notion-style markdown tree plus People markdown/CSV.
- Real-time change feed with presence, `?since=` resume and ping/pong.
- Yrs CRDT merge for page title and block text, with client-side awareness
  cursors and selections.
- Optional [Resend email notifications](#set-up-email-notifications-with-resend)
  for replies, mentions and weekly workspace and page update digests.

### API and server

- Stable v1 routes and a versioned `/api/v2` contract.
- `Ion-Of-Notes-Version` header, Bearer auth, structured `ApiError`,
  capabilities and request IDs.
- Cursor pagination with `ListResponse`, opaque cursors and `page_size`.
- Rich text, block metadata/children, typed properties, databases, data
  sources and views.
- Comments, users, file uploads and attachments.
- Webhook subscriptions, HMAC-SHA256 signatures, aggregation, a persistent
  outbox, background retries and a dead-letter/requeue path.
- Rate limits, request-size/block limits and `Retry-After` guidance.
- Axum/Tokio/Tower HTTP adapter with graceful shutdown.
- SQLite persistence (`--database`), Argon2id accounts, opaque sessions and
  JSON→SQLite migration.
- WebSocket `/ws/workspace/{id}` change feed, presence, CRDT sync/update and
  awareness.
- TLS webhook delivery with ureq/rustls, no automatic redirects.
- Shared SQLite rate-limit budgets across server instances using the same file.
- Remote desktop transport: `--server`/`--token` over REST + background
  WebSocket, with reconnect, `?since=` resume and a remembered session.
- Settings → Server login form: server URL, email, masked password,
  background connect/disconnect, live local/remote switching and startup
  session restore.

### AI assistant (optional)

In **Settings → AI assistant**, select a provider, configure its endpoint,
and choose a discovered model. **Refresh** reloads the model list.
**Ask a test question** is available once a model is selected. The test shows
when the provider reports that the model needs to load and when the response
starts streaming.

- Assistant requests over HTTP use the same OpenAI-compatible model list and
  chat completion endpoints for all three providers. [Ollama compatibility](https://docs.ollama.com/api/openai-compatibility) · [LM Studio compatibility](https://lmstudio.ai/docs/developer/openai-compat) · [Llama App API](https://llama.app/docs/api)
- Ollama can use its CLI in `PATH` or its HTTP service at
  `127.0.0.1:11434`. For older Ollama servers, ion-of-notes uses the native API
  when the compatible route is unavailable.
- The prefilled LM Studio endpoint is `127.0.0.1:1235` for this workspace.
  LM Studio documents `1234` as its factory default. Use the listening port
  shown by your installation. [LM Studio quickstart](https://lmstudio.ai/docs/developer/rest/quickstart)
- Llama App uses `127.0.0.1:9931` with `llama serve`. If you run a standalone
  llama.cpp server on another port, enter that endpoint. The connection status
  also reports a Llama executable found in `PATH`. [Llama App API](https://llama.app/docs/api) · [Llama CLI](https://llama.app/docs/cli)

## Requirements

- Rust **1.99.1** (edition 2024), selected by `rust-toolchain.toml`.
- A C compiler for bundled SQLite:
  - Windows: Visual Studio Build Tools with the MSVC C++ workload.
  - Linux: `build-essential` or equivalent.
  - macOS: Xcode Command Line Tools.
- PowerShell 7 (`pwsh`) for the optional quality scripts. On Linux/macOS,
  install PowerShell or run the underlying `cargo` commands directly.
- No Node.js, browser engine or web view is required.
- Optional: Ollama, LM Studio, or llama.cpp for the AI assistant.

## Quick start (desktop)

```sh
git clone <your-repository-url> ion-of-notes
cd ion-of-notes
cargo run --release
```

The window opens at 1322×861 logical points. On first start a neutral demo
workspace is created.

Data locations:

- Windows: `%LOCALAPPDATA%\ion-of-notes\workspace.json` and `collab.json`
- macOS/Linux: `$HOME/ion-of-notes/workspace.json` and `collab.json`
- Remote mode: `remote-session.json` in the same folder (token only; never the
  password)

`workspace.json` and `collab.json` are separate documents, so a corrupt
collaboration file cannot destroy pages.

### Set up spell checking

1. Get a matching Hunspell `.aff` and `.dic` pair in UTF-8 for each language
   you want to check. Each file can be up to 32 MiB.
2. In the desktop app, open **Settings → Features → Dictionaries** and choose
   **Add dictionary…**. Enter a display name and language code, such as
   `English` and `en-us`, and choose the two files. The app validates the pair
   before enabling it. This page also lets you edit or remove dictionaries.
3. Under **Settings → Preferences → Language and time**, open **Spellchecker
   languages** and select the dictionaries you want to use together. A word is
   accepted when any enabled dictionary recognizes it.

Spell checking runs locally. The desktop preferences remember the file paths,
so keep the dictionary files at those locations or update their paths in
**Dictionaries** after moving them.

## Run the API server

The server is optional. Without `--database` it uses the JSON documents; with
`--database` it uses SQLite.

```sh
# JSON persistence (same documents as the desktop)
cargo run --release -- --serve 127.0.0.1:8787

# SQLite persistence; an empty database imports the JSON documents once
cargo run --release -- --serve 127.0.0.1:8787 --database data/ion-of-notes.sqlite3
```

Stop with `Ctrl+C`; the Axum adapter shuts down gracefully. In a container,
`SIGTERM` from `docker stop`/`docker compose down` also shuts it down cleanly.

### Server-only binary

For a headless build without eframe/egui/wgpu:

```sh
cargo build --release --no-default-features --bin ion-of-notes-server
./target/release/ion-of-notes-server --serve 0.0.0.0:8787 --database data/ion-of-notes.sqlite3
```

The desktop binary (`cargo run`) and the server binary share the same
`app::serve` composition path; only the desktop binary needs the `desktop`
feature.

### Docker Compose

```sh
cp secrets/owner_password.txt.example secrets/owner_password.txt
# edit secrets/owner_password.txt and set a strong password
docker compose up --build
curl http://127.0.0.1:8787/health
curl http://127.0.0.1:8787/ready
```

The `ion-data` volume (Docker name `ion-of-notes-data`) keeps the SQLite
workspace and collaboration state across container recreation.
`docker compose down` keeps the volume; add `-v` to remove it. The owner
password is mounted as a Docker secret, not exposed in the environment. The
container runs as a non-root user, binds to loopback by default, uses a
read-only root filesystem, drops capabilities, rotates logs and uses the image
healthcheck. See [`docs/deployment.md`](docs/deployment.md) for TLS,
backups/restore, secrets, readiness/metrics, upgrades and multi-arch builds.

Health and readiness:

```sh
curl http://127.0.0.1:8787/health
curl http://127.0.0.1:8787/ready
curl http://127.0.0.1:8787/metrics
```

Open `http://127.0.0.1:8787/app` for the embedded browser UI (sign in, list and
create pages, edit block text, search and manage passwords). It is served from
the same origin with a strict CSP and needs no build step.

### Production stack with Caddy TLS

```sh
cp .env.prod.example .env.prod
# set ION_OF_NOTES_DOMAIN and point DNS at the host
cp secrets/owner_password.txt.example secrets/owner_password.txt
docker compose -f compose.prod.yml --env-file .env.prod up -d --build
```

Caddy publishes 80/443 and obtains certificates automatically; the app is only
reachable on the internal Compose network. Add `--profile backup` for a daily
online SQLite backup with retention. For a local HTTPS test, use
`deploy/Caddyfile.local` with `ION_OF_NOTES_CADDYFILE` and
`ION_OF_NOTES_DOMAIN=localhost`.

### First SQLite run and the owner account

The first SQLite run seeds the owner account from
`ION_OF_NOTES_OWNER_PASSWORD_FILE` (Docker secret) or
`ION_OF_NOTES_OWNER_PASSWORD` (environment fallback):

```sh
# PowerShell
$env:ION_OF_NOTES_OWNER_PASSWORD = "choose-a-strong-password"
cargo run --release -- --serve 127.0.0.1:8787 --database data/ion-of-notes.sqlite3
```

```bash
# bash
export ION_OF_NOTES_OWNER_PASSWORD="choose-a-strong-password"
cargo run --release -- --serve 127.0.0.1:8787 --database data/ion-of-notes.sqlite3
```

The environment variable takes precedence; `ION_OF_NOTES_OWNER_PASSWORD_FILE`
is the Docker-secret path. If neither is set, the development default
`change-me-now` is used and a warning is printed. The account is seeded
**once**; changing either source later does not change an existing password
(there is no password-reset flow yet).

### Log in and call v2

```powershell
# PowerShell
$body = @{ email = "owner@workspace.local"; password = $env:ION_OF_NOTES_OWNER_PASSWORD } | ConvertTo-Json
$session = Invoke-RestMethod -Method Post `
  -Uri http://127.0.0.1:8787/api/v2/auth/login `
  -Headers @{ "Ion-Of-Notes-Version" = "2026-11-08"; "Content-Type" = "application/json" } `
  -Body $body

$token = $session.data.token
Invoke-RestMethod -Uri http://127.0.0.1:8787/api/v2/workspace `
  -Headers @{ "Ion-Of-Notes-Version" = "2026-11-08"; "Authorization" = "Bearer $token" }
```

```bash
# bash
TOKEN=$(curl -s http://127.0.0.1:8787/api/v2/auth/login \
  -H 'Ion-Of-Notes-Version: 2026-11-08' \
  -H 'Content-Type: application/json' \
  -d '{"email":"owner@workspace.local","password":"change-me-now"}' \
  | sed -n 's/.*"token":"\([^"]*\)".*/\1/p')

curl -s http://127.0.0.1:8787/api/v2/workspace \
  -H 'Ion-Of-Notes-Version: 2026-11-08' \
  -H "Authorization: Bearer $TOKEN"
```

v1 routes (`/api/workspace`, `/api/pages`, …) stay stable and do not require
the v2 version header. v2 routes require both the version header and a Bearer
token, except login.

### WebSocket endpoint

```text
ws://127.0.0.1:8787/ws/workspace/{workspace_id}?token={session}&since={seq}
```

The `Authorization: Bearer` header is also accepted. Messages are JSON text
frames tagged by `type`:

- Server → client: `ready`, `change`, `presence`, `crdt_sync`, `crdt_update`,
  `awareness`, `pong`, `error`.
- Client → server: `ping`, `crdt_sync`, `crdt_update`, `awareness`.

The socket matches the server workspace (`401`/`404` on failure), replays
changes after `since`, and broadcasts committed changes, CRDT updates and
awareness. See [`docs/api-contract.md`](docs/api-contract.md) for payloads.

### Connect the desktop to a server

The desktop can use the remote HTTP/WebSocket transport instead of the
in-process server:

```sh
cargo run --release -- --server http://127.0.0.1:8787 --token <session-token>
```

`--token` is the session token returned by `/api/v2/auth/login` (or
`owner-token` when the server has no auth store). The desktop loads the
workspace over REST and keeps the change feed, CRDT updates and awareness on a
background WebSocket. Without `--server`, the desktop stays fully local.

You can also connect from **Settings → Server** by entering the server URL,
email and password. Login/connect runs in the background, so the window keeps
rendering. A successful login stores the token in `remote-session.json`;
starting with `--server` restores it automatically. The password is never
persisted and is cleared after a successful login. Disconnect removes the saved
session.

## Set up email notifications with Resend

Email notifications run on an authenticated server. For Docker Compose:

1. Create a Resend sending API key and put it in
   `secrets/resend_api_key.txt`. Git ignores this file. The app's UID 10001
   inside the Linux container needs read access to the secret.
2. Set the sender in `.env` for local Compose or `.env.prod` for production,
   using an address on a domain you have verified with Resend.

   ```dotenv
   ION_OF_NOTES_EMAIL_FROM="Ion Notes <notifications@example.com>"
   ```

3. Start or update the server with the optional `compose.email.yml` override
   after completing the base stack setup above.

   ```sh
   # Local stack
   docker compose -f compose.yml -f compose.email.yml up -d --build

   # Production stack
   docker compose --env-file .env.prod -f compose.prod.yml -f compose.email.yml up -d --build
   ```

4. Sign in with an account that uses a real inbox. In the desktop app, open
   **Settings → Notifications → Test email delivery**. In the browser client
   at `/app`, choose **Send test email**. Provider acceptance confirms that
   Resend accepted the request. Check the inbox to confirm arrival.

Enable **Replies and mentions**, **Workspace digest** or **Page updates** in
the same settings. Weekly digests run on Mondays at 08:00 UTC when there is
activity to report. **Page updates** covers pages you create and pages you
follow from their page actions menu. Workspace owners can control both digest
types in **Settings → Workspace → General → Email policy**.

For a server started directly with `--serve`, set
`ION_OF_NOTES_EMAIL_FROM` and either `RESEND_API_KEY_FILE` or
`RESEND_API_KEY` in the server environment, then restart the authenticated
server. See [optional email notifications](docs/deployment.md#13-optional-email-notifications)
for sender restrictions and deployment details.

## Import and export workspace content

In the desktop app, open **Settings → Workspace → General → Export** to
save the Markdown page tree. In **Settings → Workspace → Import**, choose the
export folder or select or drop one or more files. ZIP archives and exported
folders preserve the page hierarchy. The importer converts Markdown, UTF-8
text, CSV, HTML, text-based PDF, DOCX, and EPUB to editable content. PDF import
requires a text layer. The converted batch must fit the server's 2 MiB
request limit.

## Configuration

| Variable                              | Default                             | Purpose                                                                                                  |
| ------------------------------------- | ----------------------------------- | -------------------------------------------------------------------------------------------------------- |
| `ION_OF_NOTES_OWNER_PASSWORD`         | unset (debug only: `change-me-now`) | Password for the seeded owner on the first SQLite run (environment fallback)                             |
| `ION_OF_NOTES_OWNER_PASSWORD_FILE`    | unset                               | File containing the owner password; used by Compose secrets                                              |
| `ION_OF_NOTES_ALLOW_DEFAULT_PASSWORD` | unset                               | `1` allows the development owner password in debug builds only                                           |
| `ION_OF_NOTES_ALLOW_INSECURE_SERVER`  | unset                               | `1` allows an unauthenticated `NoAuthStore` server on a non-loopback address (isolated development only) |
| `ION_OF_NOTES_TRUSTED_PROXIES`        | loopback only                       | Comma-separated proxy IPs (or `*`) whose `X-Forwarded-For` / `X-Real-IP` are trusted                     |
| `ION_OF_NOTES_POSTGRES_URL`           | unset                               | Use PostgreSQL for workspace/collab/auth (build with `--features postgres`)                              |
| `ION_OF_NOTES_REDIS_URL`              | unset                               | Use Redis for shared rate limits (build with `--features redis`)                                         |
| `ION_OF_NOTES_BIND`                   | `127.0.0.1`                         | Host bind address published by `compose.yml`                                                             |
| `ION_OF_NOTES_PORT`                   | `8787`                              | Host port published by `compose.yml`                                                                     |
| `ION_OF_NOTES_SHOW`                   | unset                               | Open one pictured UI state for screenshots                                                               |
| `ION_OF_NOTES_LOCALE`                 | `en`                                | Initial locale (`en`, `pt-BR`, `eo`)                                                                     |
| `ION_OF_NOTES_OLLAMA_MODEL`           | `llama3.2` / detected               | Preferred Ollama model                                                                                   |
| `ION_OF_NOTES_WEBHOOK_INTERVAL_SECS`  | `30`                                | Webhook flush/retry worker interval                                                                      |
| `ION_OF_NOTES_EMAIL_FROM`             | unset                               | Resend sender address on the authenticated server                                                        |
| `RESEND_API_KEY_FILE`                 | unset                               | Path to the Resend API key file, including the Compose secret                                            |
| `RESEND_API_KEY`                      | unset                               | Optional direct Resend API key on the server, with precedence over the file                              |
| `ION_OF_NOTES_DOMAIN`                 | unset                               | Public hostname for `compose.prod.yml` / Caddy                                                           |
| `ION_OF_NOTES_IMAGE`                  | `ion-of-notes-server:local`         | Image used by `compose.prod.yml`                                                                         |
| `ION_OF_NOTES_CADDYFILE`              | `./deploy/Caddyfile`                | Caddyfile mounted by `compose.prod.yml`                                                                  |
| `ION_OF_NOTES_BACKUP_RETENTION_DAYS`  | `7`                                 | Backup archive retention for the `backup` profile                                                        |
| `OLLAMA_HOST`                         | `127.0.0.1:11434`                   | Ollama service host and port                                                                             |
| `RUST_LOG`                            | `info,tower_http=info`              | Server tracing filter                                                                                    |

### Preview states

Set `ION_OF_NOTES_SHOW` to capture one pictured state:

```sh
ION_OF_NOTES_SHOW=settings-general cargo run -- --screenshot shots/settings.png
```

Accepted values: `library`, `share`, `inbox`, `settings`, `settings-general`,
`settings-people`, `settings-offline`, `settings-server`,
`search`, `tasks`,
`newtab`, `ai`, `shortcuts`, `iconpicker`, `pageactions`, `discussions`,
`onboarding`, `templates`.

## Development

```sh
cargo build
# 325 core tests without eframe/egui/wgpu
cargo test --all-targets --no-default-features
# 52 desktop tests with the default-on desktop feature
cargo test --features desktop --test ui --test fidelity --test ui_crdt --test screenshot
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

`cargo test --all-targets` still runs all default-feature tests (376), but the
two passes above avoid linking the window into the core test binaries.

Full gate, including Markdown link/Mermaid/table checks:

```sh
pwsh -File scripts/quality.ps1
```

### Smoke tests

Smoke tests exercise the shipped artifacts, not just the in-process router.
`cargo test --test smoke` needs no Docker and runs in the normal test passes;
the two PowerShell scripts are separate artifact-level smokes and are opt-in
because the Docker one builds an image.

```sh
# Real Axum listener: /health, /ready, /metrics and an authenticated v2 request
cargo test --test smoke

# Build/run the headless server binary with a temporary SQLite database,
# check the operational endpoints and create/read a page
pwsh -File scripts/smoke-server.ps1

# Opt-in Docker Compose smoke: build, health, v2, page write/read, recreate and
# verify the page survives in an isolated smoke volume
pwsh -File scripts/smoke-docker.ps1
```

`smoke-server.ps1` accepts `-SkipBuild` when the release binary already exists.
`smoke-docker.ps1` exits with a clear message when Docker is not running; it
does not touch the normal `ion-data` volume.

Screenshot mode renders about 120 frames, writes a PNG and exits:

```sh
cargo run -- --screenshot shots/now.png
```

CI runs formatting, clippy (both feature sets), the core + desktop tests, a
release build and a `cargo audit` security job. GitHub uses
`.github/workflows/ci.yml` on Windows plus a Linux container smoke job; GitLab
uses `.gitlab-ci.yml` on a pinned Linux Rust image and runs the same
`scripts/quality.ps1` gate. Actions and base images are pinned; Renovate
proposes dependency updates.

## Project layout

```text
src/
  main.rs          CLI wiring only (desktop, --screenshot, --serve)
  bin/
    ion-of-notes-server.rs  server-only entry point (no desktop feature)
  app.rs           composition root
  model.rs         facade: declarations, re-exports, time helpers
  model/           rich text, blocks, properties, databases, views, files,
                   comments, users, pages, workspace, seed, search, diff,
                   index, settings
  auth.rs          accounts, Argon2id, sessions
  collab.rs        roles, sharing, sync log, versions, realtime DTOs
  collab/          export tree
  store.rs         WorkspaceStore, CollabStore, AuthStore, RateLimitStore ports
  store/sqlite.rs  SQLite adapter and JSON migration
  server.rs        facade: contract DTOs, WorkspaceApi, WorkspaceServer state
  server/          routes (v1/v2/capabilities), handlers, response helpers,
                   Axum/WebSocket, realtime hub, CRDT, webhooks, limits
  client.rs        the UI's only data access
  client/retry.rs  retry policy
  ui.rs            UI facade (desktop feature)
  ui/              state, commands, rendering, dialogs, client CRDT session
  ui/apply/        command families behind apply_commands
  ui/render/content/ page, blocks, cursors
  ui/dialogs/settings_pages/ one module per settings page
  templates.rs     starter templates
  ai_provider.rs   Assistant provider routing and shared OpenAI-compatible HTTP client
  ollama.rs        Native Ollama API and CLI helpers
  shortcuts.rs     keyboard table
  screenshot.rs    PNG output (desktop feature)
  cli.rs           argument parsing
  i18n.rs          locale switching
tests/             one integration-test crate per module (325 tests)
Dockerfile         multi-stage server-only image
compose.yml        development/self-hosted server stack
compose.prod.yml   production app + Caddy TLS + optional backup profile
.env.example       Compose bind/port/log template
.env.prod.example  Production domain/image/backup template
docker-bake.hcl    linux/amd64 + linux/arm64 build target
rust-toolchain.toml pinned Rust 1.99.1 + rustfmt/clippy
renovate.json      Cargo, GitHub Actions and Docker updates
.editorconfig      indentation and line-ending baseline
secrets/
  owner_password.txt.example  Docker secret template
deploy/
  Caddyfile          Production Caddyfile
  Caddyfile.local    Local tls internal test
  Caddyfile.example  TLS reverse-proxy example
```

Dependency direction: `ui → client → server → model`, `server → store`; `app`
wires the concrete adapters. `model` and `collab` know nothing about egui,
eframe, JSON files or sockets.

## Documentation

| Read                                                             | Why                                                      |
| ---------------------------------------------------------------- | -------------------------------------------------------- |
| [`docs/index.md`](docs/index.md)                                 | Reading order and source-of-truth rules                  |
| [`docs/architecture.md`](docs/architecture.md)                   | Layers, modules, request/persistence flows               |
| [`docs/deployment.md`](docs/deployment.md)                       | Container deployment, TLS, backups, secrets and upgrades |
| [`docs/contributor-guide.md`](docs/contributor-guide.md)         | SDD/TDD workflow and where code belongs                  |
| [`docs/ui-guidelines.md`](docs/ui-guidelines.md)                 | Alignment, spacing and design constants                  |
| [`docs/security-hardening.md`](docs/security-hardening.md)       | Auth boundary, sessions, login limits and webhook egress |
| [`docs/authorization.md`](docs/authorization.md)                 | Roles, capabilities and page access                      |
| [`docs/persistence-integrity.md`](docs/persistence-integrity.md) | Atomic snapshots, failure reload and backup/restore      |
| [`docs/performance-roadmap.md`](docs/performance-roadmap.md)     | Deferred performance/scale work and measurements         |
| [`docs/review-response.md`](docs/review-response.md)             | Finding → response → spec → evidence map                 |
| [`docs/refactoring-roadmap.md`](docs/refactoring-roadmap.md)     | Implemented and deferred general refactors               |
| [`docs/testing.md`](docs/testing.md)                             | Test strategy, crates and fakes                          |
| [`docs/glossary.md`](docs/glossary.md)                           | Shared vocabulary                                        |
| [`docs/api-contract.md`](docs/api-contract.md)                   | Implemented v1/v2 routes and WebSocket messages          |
| [`docs/public-api-analysis.md`](docs/public-api-analysis.md)     | Public API analysis and v2 roadmap                       |
| [`docs/clean-room.md`](docs/clean-room.md)                       | Allowed sources, evidence levels, stop conditions        |
| [`docs/review-findings.md`](docs/review-findings.md)             | Review findings and follow-ups                           |
| [`spec/README.md`](spec/README.md)                               | Spec index and status                                    |
| [`AGENTS.md`](AGENTS.md)                                         | Working rules for agents and contributors                |

## Current limitations

- Remote mode remembers the session token in
  `remote-session.json` (a bearer secret; clear it with Disconnect). The
  password is never persisted.
- Login and the initial workspace fetch run in the background. Individual
  CRUD REST calls remain synchronous and can briefly block on a slow server;
  awareness sent while the socket is disconnected is dropped.
- CRDT covers page title/block text. Block structure, properties and databases
  remain REST-owned.
- The remote-caret overlay uses first-line width, so multi-line positions are
  approximate.
- SQLite is single-node; PostgreSQL and Redis are optional adapters, and
  multi-node realtime fan-out is not implemented.
- Registration is invite-first and password reset is owner-driven; email
  verification and self-service reset tokens are not implemented.
- The browser UI covers login/register, pages, block text, search and passwords;
  it does not wire real-time WebSockets yet.
- A development Compose stack and a production `compose.prod.yml` with Caddy
  TLS are included; automatic backups are optional via the `backup` profile.
  See `docs/deployment.md` for DNS, secrets, backups and upgrades.
- Webhooks use a persistent outbox, background retry worker and dead-letter
  store; an external queue and private CA/mTLS setup are not included.
- B3 own-account capture remains blocked by the strict clean-room scope.

## Open source

`ion-of-notes` is open source under the **MIT** license (see [`LICENSE`](LICENSE)).

## Provenance and disclaimers

The full legal and safety notice is in [`DISCLAIMER.md`](DISCLAIMER.md). The
short version:

### Independent implementation

`ion-of-notes` is an independent workspace project. It is **not affiliated
with, endorsed by, sponsored by, or approved by Notion Labs, Inc.** “Notion” is
a trademark of Notion Labs, Inc. Any comparison to Notion or other workspace
products is descriptive only and does not imply compatibility, endorsement or
partnership.

### Clean-room process

The project follows a strict public-behavior-only clean-room process. The 98
`reference/` pictures (the original 29 plus the later build) are the primary
visual source of truth; the 72 `screenshots/` pictures are local later-build
evidence. No original program, file, asset, traffic capture, source map or
decompiled code is read, run or copied. This is an independent reimplementation;
it does **not** claim wire compatibility with any third-party service. See
[`docs/clean-room.md`](docs/clean-room.md) and
[`docs/reverse-engineering-log.md`](docs/reverse-engineering-log.md).

### AI-assisted development

This repository was built with **substantial AI assistance** from a written
request and public documentation. AI-generated code and documentation can
contain mistakes, omissions, insecure patterns or outdated assumptions. The
test suite, `clippy` and documentation checks are necessary but not sufficient
for production use.

Review, audit and test the code before deploying it — especially authentication,
session handling, persistence, networking, webhook delivery and anything exposed
to untrusted input. The software is provided under the MIT license **without
warranty**, and you are responsible for your deployment, data, backups and
security posture.

### No production security guarantee

This is a self-hosted project under active development. Do not expose the server
directly to the public internet without TLS termination, a reverse proxy,
backups and a security review. The development owner password must not be used
in production; set `secrets/owner_password.txt` (or
`ION_OF_NOTES_OWNER_PASSWORD`) before the first SQLite run.
