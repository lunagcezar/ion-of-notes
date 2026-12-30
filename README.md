# ion-of-notes

<p align="center">
  <img src="docs/assets/app.png" alt="ion-of-notes main screen" width="100%" />
</p>

A self-hosted, local-first workspace for notes, pages and databases. Built
independently in Rust with **eframe/egui** for the desktop window and
**Axum/Tokio/Tower** for the optional HTTP/WebSocket server.

The desktop runs an in-process server and needs no separate server installation.
The same workspace contract is also exposed over a loopback API, with accounts, sessions, SQLite
persistence, a versioned change feed, WebSocket CRDT sync and signed webhooks.

Documentation and source code are written in English while the interface
ships in English, Brazilian Portuguese and Esperanto. The project is built
spec-first (`spec/`) and test-first (`cargo test`); the documentation hub is
[`docs/index.md`](docs/index.md).

> **AI-assisted and independent project.** This repository was built with
> substantial AI assistance and is not affiliated with Notion Labs, Inc. Review
> and test it before production use. See
> [Provenance and disclaimers](#provenance-and-disclaimers) and the full
> [`DISCLAIMER.md`](DISCLAIMER.md).

## E2EE production disclaimer

**E2EE production disclaimer:** end-to-end encrypted workspaces are supported
for production use by project decision (spec 0670). They have **not** undergone
an independent third-party cryptographic audit, and the project provides no
absolute security guarantee. Before storing sensitive data: keep tested
offline backups, protect and test your recovery key and trusted devices, verify
the recovery matrix in [`docs/security/e2ee.md`](docs/security/e2ee.md), and
review the source and operational configuration for your threat model. Shared
MLS pages cannot be recovered from a server backup alone without a remaining
authorized device.

## Features

### Desktop workspace

- Local workspace catalog with multiple workspaces (create, switch, rename,
  delete), durable checkpoints before switches and explicit recovery when a
  local profile cannot be opened.
- Page tree, favorites, animated personalized sidebar tabs and presets,
  custom sections/shortcuts, breadcrumbs, navigation history, peek modes and
  quick search (`Ctrl+K`).
- Block editor: headings, paragraphs, bullets, numbered lists, to-dos, quotes,
  callouts, code, dividers, tables, toggles, child pages, column lists and
  unsupported-block placeholders.
- Drag-to-reorder, cross-block drag and character selection across blocks,
  block handles, slash menu, markdown shortcuts, undo/redo, multi-block
  selection, anchored floating toolbar and table row actions.
- Page actions: emoji/icon catalog, custom emoji and uploads, gradient or
  uploaded covers with focus/crop, lock, archive, trash/restore, offline
  availability, table of contents, discussions, inline comments and followed
  page update emails.
- Library table/board views, filters, sharing dialog, Inbox and context
  actions; database calendar with configurable week start; version history
  (newest 50 snapshots per page) and export tree.
- Light/dark themes, high contrast, custom fonts, full-width and small-text
  modes, zoom, page icons/covers and starter templates.
- Personal settings: profile name and photo, active sessions/sign out, password
  change, account deletion guard, email notification choices, language,
  date/time/number formats, time zone and link to responsive browser settings.
- Workspace settings: name/icon, landing page, sidebar layout and tab presets,
  People management (invitations, roles, groups), email policy and import/export.
- Localization: English, Brazilian Portuguese and Esperanto for the desktop
  and the administrative portal, including locale-aware dates, numbers and server status.
- Local, multilingual [spell checking](#set-up-spell-checking) with Spellbook
  and user-provided Hunspell dictionaries, plus spelling marks on pages.
- Durable local editing: ordered background persistence, visible save status,
  failed-save retry, non-blocking structural saves, imports and workspace
  transitions, temporary-workspace recovery copies and delayed/stopped-worker
  recovery views.
- Screenshot mode for reproducible visual checks and a debug-only component
  gallery for shared controls.

### Collaboration and sharing

- Accounts, roles (owner/member/guest), invitations, workspace groups,
  sharing grants and a people directory.
- Versioned sync log and page snapshots (lazy JSON history on the desktop;
  incremental `collab_versions` rows in SQLite).
- Page and block comments with anchors, reactions, attachments (up to three)
  and display names separate from access grants.
- Export to a Notion-style markdown tree plus People markdown/CSV.
- Real-time change feed with presence, `?since=` resume, single-use socket
  tickets and ping/pong.
- Yrs CRDT merge for page title, block text, block structure, page properties
  and database row registers, with client-side awareness cursors and
  selections.
- Optional [Resend email notifications](#set-up-email-notifications-with-resend)
  for replies, mentions, weekly workspace digests and followed/authored page
  update digests, with test delivery and workspace email policy.
- Browser push and PWA support were retired with the web editor (spec 0668);
  keys are configured on the server.

### API and server

- Stable v1 routes and a versioned `/api/v2` contract.
- `Ion-Of-Notes-Version` header, Bearer auth, structured `ApiError`,
  capabilities and request IDs.
- Cursor pagination with `ListResponse`, opaque cursors and `page_size`.
- Rich text, block metadata/children, typed properties, databases, data
  sources and views.
- Comments, users, file uploads and attachments.
- Account profile, avatar, session listing/revocation, password change and
  owner-driven member password reset; invite registration with single-use
  tokens.
- Webhook subscriptions, HMAC-SHA256 signatures, aggregation, a persistent
  outbox, background retries and a dead-letter/requeue path.
- Rate limits, request-size/block limits and `Retry-After` guidance.
- Axum/Tokio/Tower HTTP adapter with graceful shutdown.
- SQLite persistence (`--database`), Argon2id accounts, opaque sessions,
  JSON→SQLite migration, normalized pages/blocks and incremental
  `collab_versions` page-history rows.
- WebSocket `/ws/workspace/{id}` change feed, presence, CRDT sync/update and
  awareness; single-use short-lived realtime tickets.
- TLS webhook delivery with ureq/rustls, no automatic redirects.
- Shared SQLite rate-limit budgets across server instances using the same file;
  optional PostgreSQL and Redis adapters behind features.
- Remote desktop transport: `--server`/`--token` over REST + background
  WebSocket, with reconnect, `?since=` resume, non-blocking CRUD, background
  member directories and a remembered session (`0600` on Unix, protected
  owner-only DACL on Windows).
- Settings → Server login form: server URL, email, masked password,
  background connect/disconnect, live local/remote switching and startup
  session restore.
- Minimal administrative web portal at `/` and `/admin` (no document editing):
  invitation registration, email verification/password reset, account/profile/
  password/session management, member/invitation administration, operational
  links, client download guidance and read-only encrypted-device metadata.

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

- Rust **1.100.1** (edition 2024), selected by `rust-toolchain.toml`.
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

The window opens at 1322×861 logical points. On first start, choose a local
workspace, anonymous use, or a self-hosted server. A local workspace starts
with a demo and saves data on the device. Anonymous use starts with the same
demo in memory, with an option to export a recovery copy before leaving.
To sign in to a self-hosted server, enter its URL, email and password.
The desktop can connect from **Settings → Server** and return to local storage
without restarting. Normal startup resumes a remembered server session.
**Log out** in the workspace menu returns to sign-in. Closing the sign-in
form returns to the startup choices.

### Build the desktop on Linux

On Arch Linux, install the compiler, native libraries and Rust toolchain
manager. From the source checkout, run:

```sh
sudo pacman -S --needed base-devel rustup pkgconf libxkbcommon libxkbcommon-x11 wayland mesa
rustup toolchain install 1.100.1
cargo build --locked --bin ion-of-notes
cargo run --locked --bin ion-of-notes
```

The desktop needs a Wayland or X11 session. On WSL2, start it from a distro
with WSLg. For a checkout under `/mnt/c`, set
`CARGO_TARGET_DIR="$HOME/.cache/ion-of-notes/target"` to build on the Linux
filesystem. The server can be built without the desktop with
`cargo build --locked --no-default-features --bin ion-of-notes-server`.

When installing the desktop binary separately from the checkout, install
`vendor/dictionaries/` alongside it as `dictionaries/`, or install the
directory under `share/ion-of-notes/dictionaries/` in the installation prefix.

### Desktop data locations

- Default desktop profile: one SQLite database, `ion-of-notes.sqlite3`, under
  the platform data directory (`%LOCALAPPDATA%\ion-of-notes` on Windows;
  `$HOME/.local/share/ion-of-notes` or the legacy `$HOME/ion-of-notes` on
  Linux). Schema v6 holds normalized pages/blocks, collaboration state,
  page versions and desktop catalog metadata/inactive workspace snapshots.
- Explicit JSON-path constructors remain available for tests and compatible
  embedding. The SQLite default seeds fresh profiles directly and never imports
  or modifies unrelated JSON files.
- Remote mode keeps server and account metadata in `remote-session.json`.
  The desktop prefers Windows Credential Manager, macOS Keychain or Secret
  Service on Linux/BSD. A private file can hold the token if native storage
  is disabled or unavailable. Use **Disconnect** to clear the saved session.
- SQLite server mode (`--database`): the same SQLite schema stores workspace
  metadata, pages/blocks, collaboration state, page versions, accounts,
  sessions and integration tokens.

If a local profile cannot be opened, the desktop opens an explicit temporary
workspace in memory instead of overwriting the files; edits can be exported to
a recovery copy or retried against local storage.

### Set up spell checking

1. Open **Settings → Features → Dictionaries** to browse and enable the
   [bundled dictionaries](vendor/dictionaries/README.md). The bundled
   dictionary matching the interface language is enabled on first use; an
   explicit empty selection is preserved.
2. To add another language, choose **Add dictionary…** and select a matching
   UTF-8 Hunspell `.aff` and `.dic` pair. Each file can be up to 32 MiB. Enter
   a display name and language code, such as `English` and `en-us`. The app
   validates the pair before enabling it. You can edit or remove your additions
   from this page.
3. Under **Settings → Preferences → Language and time**, open **Spellchecker
   languages** and select the dictionaries you want to use together. A word is
   accepted when any enabled dictionary recognizes it.

Spell checking runs locally. The desktop preferences remember the file paths,
so keep the dictionary files at those locations or update their paths in
**Dictionaries** after moving them.

### Images in a page

Drop an image file into the editor to insert it between blocks. Drag either
side handle to resize it around the center of the content column. Use the
image controls to add a caption or comment, crop, open the viewer, or download
the uncropped PNG. In the viewer, use the zoom buttons or scroll wheel, then
drag to pan. Escape returns to the page.

Open a block's actions from its handle or with **Ctrl+/**. Search includes
block types and block colors. Hover a link to another workspace page for a
short excerpt. External links show their address in plain text.

## Run the API server

### PostgreSQL and Redis

A server compiled with `external` can store workspace data, collaboration and
accounts in PostgreSQL and share workspace rate-limit counters through Redis.
Provision both services on a network the server can reach. PostgreSQL uses
the native adapter's unencrypted database connection, so keep that connection
on a private network or behind a secure tunnel.

Set `ION_OF_NOTES_POSTGRES_URL` and `ION_OF_NOTES_REDIS_URL` in the
environment before starting the server. Keep credentials out of version
control. The native and Compose build commands are:

```sh
cargo build --locked --no-default-features --features external --bin ion-of-notes-server
docker compose -f compose.yml -f compose.external.yml up --build
```

The Compose override uses the owner-password secret and container controls
from the base stack. PostgreSQL takes precedence over the SQLite path in
the base stack. Use a separate migration for data already stored in SQLite.

### SQLite and JSON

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

### Packaging client and server

Bilingual scripts package the two main binaries for each platform (client and
server) with `manifest.json`, `SHA256SUMS`, licenses, shared dictionaries and
a compressed archive under `dist/`:

```bash
bash scripts/bash/package-linux.sh --profile release
bash scripts/bash/package-android.sh --profile release --abi arm64-v8a
bash scripts/bash/package-windows.sh --profile release --docker
# PowerShell counterparts:
pwsh -File scripts/powershell/package-linux.ps1 -Profile release
pwsh -File scripts/powershell/package-android.ps1 -Profile release -Abi arm64-v8a
pwsh -File scripts/powershell/package-windows.ps1 -Profile release -Docker
```

See [`docs/operations/packaging.md`](docs/operations/packaging.md) for artifact
layouts, Android `adb` install steps, Docker/cross toolchains and verification.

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
healthcheck. See [`docs/operations/deployment.md`](docs/operations/deployment.md) for TLS,
backups/restore, secrets, readiness/metrics, upgrades and multi-arch builds.

Health and readiness:

```sh
curl http://127.0.0.1:8787/health
curl http://127.0.0.1:8787/ready
curl http://127.0.0.1:8787/metrics
```

Open `http://127.0.0.1:8787/` for the minimal administrative portal (sign in/
register by invitation, verify email, reset password, manage account sessions
and member invitations, check server status and view read-only device
metadata). Document editing/E2EE require native clients. It is served from the
same origin with a strict CSP and needs no build step.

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
is the Docker-secret path. Production requires one of these sources; debug
builds may opt into the development password `change-me-now` with
`ION_OF_NOTES_ALLOW_DEFAULT_PASSWORD=1`. The account is seeded **once**;
changing the source later does not change an existing password. Signed-in users
can change their own password in Account settings, and the owner can reset a
member's password in People settings; both revoke that member's sessions.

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
ws://127.0.0.1:8787/ws/workspace/{workspace_id}?ticket={ticket}&since={seq}
```

Obtain a single-use, short-lived ticket from `POST /api/v2/realtime/ticket`;
the `Authorization: Bearer` header is also accepted. Session tokens in the
query string are rejected. Messages are JSON text frames tagged by `type`:

- Server → client: `ready`, `change`, `presence`, `crdt_sync`, `crdt_update`,
  `awareness`, `comment_created`, `pong`, `error`.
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
rendering. Starting with `--server` can restore a remembered session for
that server. The desktop never persists the password. See the
[credential storage policy](docs/security/security-hardening.md) for fallback behavior.

For authenticated SMTP, verification links and password reset, see the
[email deployment instructions](docs/operations/deployment.md). Set
`ION_OF_NOTES_PUBLIC_URL` to the public HTTPS origin for actionable links.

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
   in the admin portal, choose **Send test email**. Provider acceptance confirms that
   Resend accepted the request. Check the inbox to confirm arrival.

Enable **Replies and mentions**, **Workspace digest** or **Page updates** in
the same settings. Weekly digests run on Mondays at 08:00 UTC when there is
activity to report. **Page updates** covers pages you create and pages you
follow from their page actions menu. Workspace owners can control both digest
types in **Settings → Workspace → General → Email policy**.

For a server started directly with `--serve`, set
`ION_OF_NOTES_EMAIL_FROM` and either `RESEND_API_KEY_FILE` or
`RESEND_API_KEY` in the server environment, then restart the authenticated
server. See [optional email notifications](docs/operations/deployment.md#13-optional-email-notifications)
for sender restrictions, digest timing and deployment details.

### Browser push (retired)

Browser push, service workers and the PWA manifest were retired with the web
document editor (specs 0667–0668). Use email notifications or native clients.

## Import and export workspace content

In the desktop app, open **Settings → Workspace → General → Export** to
save the Markdown page tree. In **Settings → Workspace → Import**, choose the
export folder or select or drop one or more files. ZIP archives and exported
folders preserve the page hierarchy. The importer converts Markdown, UTF-8
text, CSV, HTML, text-based PDF, DOCX, and EPUB to editable content. PDF import
requires a text layer. The converted batch must fit the server's 2 MiB request
limit. Parsing runs in a worker; the acknowledged import is applied atomically
and the desktop reconciles from the server snapshot if the local view diverges.

## Configuration

| Variable                              | Default                             | Purpose                                                                                                  |
| ------------------------------------- | ----------------------------------- | -------------------------------------------------------------------------------------------------------- |
| `ION_OF_NOTES_OWNER_PASSWORD`         | unset (required in production)      | Password for the seeded owner on the first SQLite run (environment fallback)                             |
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
| `ION_OF_NOTES_EMAIL_PROVIDER` | See [deployment](docs/operations/deployment.md) | Select `resend` or `smtp` for email delivery |
| `ION_OF_NOTES_EMAIL_FROM`             | unset                               | Sender address for Resend or SMTP                                                        |
| `RESEND_API_KEY_FILE`                 | unset                               | Path to the Resend API key file, including the Compose secret                                            |
| `RESEND_API_KEY`                      | unset                               | Optional direct Resend API key on the server, with precedence over the file                              |
| `ION_OF_NOTES_DOMAIN`                 | unset                               | Public hostname for `compose.prod.yml` / Caddy                                                           |
| `ION_OF_NOTES_IMAGE`                  | `ion-of-notes-server:local`         | Image used by `compose.yml` and `compose.prod.yml` (for example a pinned `ghcr.io/...` release)            |
| `ION_OF_NOTES_CADDYFILE`              | `./deploy/Caddyfile`                | Caddyfile mounted by `compose.prod.yml`                                                                  |
| `ION_OF_NOTES_BACKUP_RETENTION_DAYS`  | `7`                                 | Backup archive retention for the `backup` profile                                                        |
| `OLLAMA_HOST`                         | `127.0.0.1:11434`                   | Ollama service host and port                                                                             |
| `RUST_LOG`                            | `info,tower_http=info`              | Server tracing filter                                                                                    |

### Preview states

Set `ION_OF_NOTES_SHOW` to capture one pictured state:

```sh
ION_OF_NOTES_SHOW=settings-general cargo run -- --screenshot shots/settings.png
```

Accepted values: `library`, `library-peek`, `library-center`, `rename`,
`emoji-custom`, `asset-icon`, `discussion`, `block-comments`, `page-comment`,
`share`, `inbox`, `settings`, `settings-12h`, `settings-comma`,
`settings-general`, `settings-people`, `settings-offline`, `settings-server`,
`search`, `tasks`, `subpages`, `newtab`, `ai`, `ai-error`, `shortcuts`,
`iconpicker`, `iconpicker-icons`, `iconpicker-search`, `iconpicker-upload`,
`pageactions`, `discussions`, `onboarding`, `templates`, `slash`, `selection`,
`selection-text`, `selection-text-color`, `selection-text-link`,
`selection-comment`, `selection-react`, `selection-more`,
`customize-sidebar`, `customize-shortcut`, `customize-section`,
`customize-row-settings`, `workspace-switcher`, `workspace-create`,
`workspace-rename`, `new-workspace`, `appbar-closed`, `app-menu-file`,
`app-menu-view`, `compose-menu`, `empty-block`, `grid-menu`. Development builds
also accept `component-gallery`.

## Development

For another Rust app or game, see the [reusable project skills](docs/index.md#reusing-the-project-skills).
Start with the project brief and select only the workflows that fit the target.

```sh
cargo build
# 604 core tests without eframe/egui/wgpu
cargo test --all-targets --no-default-features
# 190 desktop UI tests with the default-on desktop feature
cargo test --features desktop --test ui --test fidelity --test ui_crdt --test screenshot
# Full default-feature suite, including visual_matrix and desktop-gated tests (845)
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --no-default-features -- -D warnings
cargo fmt --check
```

The two-pass core + desktop split avoids linking the window into the core test
binaries; `tests/visual_matrix.rs` and other desktop-gated tests run in the
full default-feature pass. The opt-in release benchmark for history
persistence and editing runs with:

```sh
$env:ION_OF_NOTES_PERF='1'
cargo test --locked --release --no-default-features --test perf -- --nocapture --test-threads=1
```

Full gate, including Markdown link/Mermaid/table checks:

```sh
pwsh -File scripts/powershell/quality.ps1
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
pwsh -File scripts/powershell/smoke-server.ps1

# Opt-in Docker Compose smoke: build, health, v2, page write/read, recreate and
# verify the page survives in an isolated smoke volume
pwsh -File scripts/powershell/smoke-docker.ps1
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
`scripts/powershell/quality.ps1` gate. On `v*` tags, `.github/workflows/release.yml`
builds Linux server and Windows desktop/server assets only after Linux and
Windows assurance jobs (server contracts, Unix session permissions, Windows
session ACL, desktop recovery/UI and a release-server restart smoke),
publishes `SHA256SUMS`, and pushes multi-architecture
(`linux/amd64`, `linux/arm64`) server images to GHCR with provenance and SBOM
attestations. Use `ION_OF_NOTES_IMAGE=ghcr.io/<owner>/ion-of-notes:v0.1.0`
with `docker compose pull && docker compose up -d --no-build`; the deployment
guide documents the local release fallback when GitHub Actions is unavailable.
Actions and base images are pinned; Renovate proposes dependency updates.

## Project layout

```text
src/
  main.rs          CLI wiring only (desktop, --screenshot, --serve)
  bin/
    ion-of-notes-server.rs  server-only entry point (no desktop feature)
  app.rs           composition root
  app/desktop_session.rs local profile, catalog ownership, remote session files
  model.rs         facade: declarations, re-exports, time helpers
  model/           rich text, blocks, properties, databases, views, files,
                   comments, users, pages, workspace, catalog, seed, search,
                   diff, index, settings, text editing
  auth.rs          accounts, Argon2id, sessions and email tokens
  collab.rs        roles, sharing, sync log, versions, realtime DTOs
  collab/          export tree, lazy page snapshots
  crdt_text.rs     shared Yrs text walk/projection
  store.rs         WorkspaceStore, CollabStore, SnapshotStore, AuthStore,
                   RateLimitStore ports and JSON adapters
  store/sqlite.rs  SQLite adapter, JSON migration, normalized pages/blocks,
                   incremental collab_versions
  store/postgres/  optional PostgreSQL adapter modules (feature postgres)
  cluster/postgres/ shared PostgreSQL lease/worker/event/content adapters
  store/redis_store.rs optional Redis rate-limit store (feature redis)
  server.rs        facade: contract DTOs, WorkspaceApi, WorkspaceServer state
  server/          routes (v1/v2/capabilities), handlers, use cases, typed
                   errors, response helpers, Axum/WebSocket, realtime hub,
                   CRDT, webhooks, limits, authorization
  server/services/ auth/account and webhook service modules
  server/email_notifications.rs, weekly_digest.rs, browser_push.rs
  client/mod.rs    typed client facade
  cluster/         coordination ports and recovery for the multi-node harness
  ops/             workspace bundles and operation errors
  client/          resource modules (pages, blocks, databases, views,
                   comments, sharing, account, webhooks, collab) + retry
  remote/          remote REST/WebSocket transport, session persistence and
                   Windows DACL helper
  ui.rs            UI facade (desktop feature)
  ui/              state, commands, rendering, dialogs, client CRDT session,
                   imports, workspace operations, local save, temporary
                   workspace recovery and transition coordination
  ui/apply/        command families behind apply_commands
  ui/transition/   departure/operation state, coordinator, presentation, recovery
  ui/render/content/ page, blocks, comments, cursors, selection toolbar
  ui/dialogs/settings_pages/ account, preferences, workspace, people,
                   notifications, dictionaries, imports, offline, AI, server
  widgets.rs       shared surfaces, headers, avatars, picker cells and buttons
  templates.rs     starter templates
  spelling.rs      Spellbook/Hunspell spellchecking
  workspace_import.rs importer for markdown/text/CSV/HTML/PDF/DOCX/EPUB/ZIP
  ai_provider.rs   Assistant provider routing and shared OpenAI-compatible HTTP client
  ollama.rs        Native Ollama API and CLI helpers
  shortcuts.rs     keyboard table
  screenshot.rs    PNG output (desktop feature)
  cli.rs           argument parsing
  i18n.rs          locale switching and plural/parameter helpers
tests/             one integration-test crate per module (604 core tests;
                   845 default-feature tests)
Dockerfile         multi-stage server-only image
compose.yml        development/self-hosted server stack
compose.prod.yml   production app + Caddy TLS + optional backup profile
.env.example       Compose bind/port/log template
.env.prod.example  Production domain/image/backup template
docker-bake.hcl    linux/amd64 + linux/arm64 build target
rust-toolchain.toml pinned Rust 1.100.1 + rustfmt/clippy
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

Architecture decisions and topic guides are listed in the
[documentation index](docs/index.md). Numbered specifications use
[four-digit filenames](spec/README.md).

| Read                                                             | Why                                                      |
| ---------------------------------------------------------------- | -------------------------------------------------------- |
| [`docs/index.md`](docs/index.md)                                 | Reading order and source-of-truth rules                  |
| [`docs/architecture.md`](docs/architecture.md)                   | Layers, modules, request/persistence flows               |
| [`docs/technical-study-guide.md`](docs/technical-study-guide.md) | Didactic study path through architecture, CRDT and egui |
| [`docs/operations/deployment.md`](docs/operations/deployment.md)                       | Container deployment, TLS, backups, secrets and upgrades |
| [`docs/operations/packaging.md`](docs/operations/packaging.md)   | Linux, Android and Windows client+server packaging scripts |
| [`docs/operations/multi-node.md`](docs/operations/multi-node.md) | Multi-node PostgreSQL/Redis, failover and Android node rehearsal |
| [`docs/operations/android-physical-validation.md`](docs/operations/android-physical-validation.md) | Physical Android ADB smoke and remaining manual checks |
| [`docs/operations/dogfooding.md`](docs/operations/dogfooding.md)                       | Daily-use trial setup, complete backup/restore drill and conlang workspace |
| [`docs/contributor-guide.md`](docs/contributor-guide.md)         | SDD/TDD workflow and where code belongs                  |
| [`docs/ui-guidelines.md`](docs/ui-guidelines.md)                 | Alignment, spacing and design constants                  |
| [`docs/security/security-hardening.md`](docs/security/security-hardening.md)       | Auth boundary, sessions, login limits and webhook egress |
| [`docs/security/authorization.md`](docs/security/authorization.md)                 | Roles, capabilities and page access                      |
| [`docs/security/persistence-integrity.md`](docs/security/persistence-integrity.md) | Atomic snapshots, failure reload and backup/restore      |
| [`docs/engineering/performance-roadmap.md`](docs/engineering/performance-roadmap.md)     | Deferred performance/scale work and measurements         |
| [`docs/review-response.md`](docs/review-response.md)             | Consolidated findings ledger and commit/evidence map      |
| [`docs/security/security-assurance.md`](docs/security/security-assurance.md)       | Security/privacy assurance register and release evidence |
| [`docs/engineering/refactoring-roadmap.md`](docs/engineering/refactoring-roadmap.md)     | Implemented and deferred general refactors               |
| [`docs/testing.md`](docs/testing.md)                             | Test strategy, crates and fakes                          |
| [`docs/glossary.md`](docs/glossary.md)                           | Shared vocabulary                                        |
| [`docs/api-contract.md`](docs/api-contract.md)                   | Implemented v1/v2 routes and WebSocket messages          |
| [`docs/research/public-api-analysis.md`](docs/research/public-api-analysis.md)     | Public API analysis and v2 roadmap                       |
| [`sdk/README.md`](sdk/README.md)                                 | TypeScript/Python SDKs, scoped tokens and n8n integration |
| [`docs/research/clean-room.md`](docs/research/clean-room.md)                       | Allowed sources, evidence levels, stop conditions        |
| [`docs/review-findings.md`](docs/review-findings.md)             | Review findings and follow-ups                           |
| [`spec/README.md`](spec/README.md)                               | Spec index and status                                    |
| [`AGENTS.md`](AGENTS.md)                                         | Working rules for agents and contributors                |

## Current limitations

- Use **single-node** deployment as the default for hosted workspaces.
  Multi-node deployment is supported with the documented PostgreSQL, Redis,
  shared-content and node-id prerequisites; see
  [the multi-node guide](docs/operations/multi-node.md). The client accepts
  ordered failover endpoints (last-good node remembered; automatic switching on
  unreachable/502/503/504 nodes) and the Linux + Android node rehearsal
  `scripts/bash/smoke-android-node.sh` records real-tablet evidence (specs
  0674/0677). The earlier missing-origin REST/CRDT duplication defect was fixed
  in spec 461 with immediate, delayed and paused-node replay regressions.
  PostgreSQL and Redis alone do not enable clustering.
- For SQLite disaster recovery, [back up the full workspace](docs/operations/deployment.md)
  with `--backup-workspace`. A database copy excludes uploaded file bodies.
- Login, the initial workspace fetch, CRUD, member directories, imports,
  catalog transitions and workspace operations run in the background with
  ordered/pending queues and recovery views. A workspace operation that owns
  storage cannot be cancelled safely; it offers waiting, recovery export and
  deferred close instead.
- CRDT covers page title, block text, block structure, page properties and
  database row registers. Other resources (files, comments, views and webhook
  metadata) remain REST-owned.
- End-to-end encrypted workspaces support private and MLS-shared revisioned
  page snapshots, trusted-device pairing, explicit readmission/recovery,
  incremental encrypted sync and conflict resolution. E2EE is supported for
  production by project decision **with the disclaimer above**; the legacy
  opaque vault, encrypted attachments and encrypted sync-log API were retired
  by spec 0654. See [encrypted desktop sharing](docs/security/e2ee.md#share-encrypted-pages-on-desktop).
- Registration is invite-first. Email verification and self-service reset
  require configured delivery for account links.
- Android native clients have emulator editing/reconnection coverage and
  physical Galaxy Tab A11+ ADB validation evidence: clean install, first frame,
  touch/soft-keyboard edit, local persistence, system-bar safe area, color
  emoji picker, Linux + Android server-node failover, IME preedit/rotation, keyboard
  insets, unacknowledged-edit recovery, offline conflict merge, history
  restore, export/backup and TalkBack accessibility (specs 0675–0680).
  Packaging is staged and verified against manifest/checksum/archive identity;
  only the independent cryptographic audit remains external. See the
  [Android release readiness matrix](docs/operations/android-release-readiness.md).
- The minimal administrative portal at `/` and `/admin` covers login/register,
  account/session/password management, invitations, server status and read-only
  device metadata; document editing, search, uploads, E2EE keys and push were
  retired (specs 0664–0668). It uses
  ticket-authenticated WebSocket change feeds and presence with conflict-safe
  REST block saves; full CRDT editing remains desktop-only.
- The JSON adapter still writes the full collaboration history document;
  SQLite stores page versions incrementally in `collab_versions`.
- A development Compose stack and a production `compose.prod.yml` with Caddy
  TLS are included; automatic backups are optional via the `backup` profile.
  See `docs/operations/deployment.md` for DNS, secrets, backups and upgrades.
- Webhooks use a persistent outbox, background retry worker and dead-letter
  store; an external queue and private CA/mTLS setup are not included.
- B3 own-account capture remains blocked by the strict clean-room scope.

## Open source

`ion-of-notes` is licensed under **GNU AGPL version 3** (see [`LICENSE`](LICENSE)).
Copyright © 2026 ion-of-notes contributors. Third-party materials retain their
own license notices.

Use the source archive for the exact release tag when distributing a release
binary. If you modify the server and let users interact with it over a network,
provide those users access to the corresponding source for your modified
version as described in section 13 of the license.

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

The project follows a strict public-behavior-only clean-room process. Reference
pictures are supplied with the task prompt and reviewed there. No original
program, file, asset, traffic capture, source map or decompiled code is read,
run or copied. This is an independent reimplementation; it does **not** claim
wire compatibility with any third-party service. See
[`docs/research/clean-room.md`](docs/research/clean-room.md) and
[`docs/research/reverse-engineering-log.md`](docs/research/reverse-engineering-log.md).

### AI-assisted development

This repository was built with **substantial AI assistance** from a written
request and public documentation. AI-generated code and documentation can
contain mistakes, omissions, insecure patterns or outdated assumptions. The
test suite, `clippy` and documentation checks are necessary but not sufficient
for production use.

Review, audit and test the code before deploying it — especially authentication,
session handling, persistence, networking, webhook delivery and anything exposed
to untrusted input. The software is provided under the GNU AGPL version 3 **without
warranty**, and you are responsible for your deployment, data, backups and
security posture.

### No production security guarantee

This is a self-hosted project under active development. Do not expose the server
directly to the public internet without TLS termination, a reverse proxy,
backups and a security review. The development owner password must not be used
in production; set `secrets/owner_password.txt` (or
`ION_OF_NOTES_OWNER_PASSWORD`) before the first SQLite run.
