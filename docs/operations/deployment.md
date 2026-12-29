# Deployment guide - ion-of-notes

**Before deploying**, single-node mode is the default recommended setup; keep
the upload directory with the database in your recovery plan. Multi-node mode
requires PostgreSQL, Redis, a shared content backend and explicit node IDs; use
the [multi-node operations guide](multi-node.md) and its rehearsal before
scaling. For SQLite use `--backup-workspace` and restore to a fresh destination
with `--restore-workspace`. The shorter `--backup` and `--restore` commands
operate on the database alone.

This guide covers the self-hosted server container from `spec-050` and the
hardening/operations work in `spec-051`. The desktop app remains a local GUI;
only the server is deployed.

## 0. Readiness status

Using the repository readiness vocabulary (`spec/README.md`):

| Level | Status | Evidence |
| ----- | ------ | -------- |
| Implemented | Complete | Compose, Dockerfile, Caddy, `/health`, `/ready`, `/metrics`, SQLite backup/restore |
| Integration verified | Complete | `tests/deployment.rs`, `tests/web.rs`, `tests/smoke.rs`, `scripts/smoke-server.ps1` |
| Operationally verified | Backup/restore rehearsal complete | `scripts/smoke_backup_restore.py`, spec-383: fresh-volume restore recovered accounts and media after source removal |
| Multi-node operation | Runtime/integration/operational verified; current schema v16; last recorded Docker rolling rehearsal schema 6→16 (2026-12-27, commit `850af42`, PostgreSQL 16.16, Redis 7.4.12, artifact `target/rolling-migration/summary.json`) | Production PostgreSQL/Redis coordination adapters, shared content, container rehearsals (startup, cross-node auth/writes/CRDT/media, backup/restore, outages, same-version replacement) and the recorded 6→16 rolling migration (derived labels, legacy/late publication recovery, mixed-version content/CRDT, blocked-write rollback, old-image guard). Schema 12-16 timestamp default/repair, identity trigger, retention index, worker renewal identity, durable deferred cleanup, ownership-lifetime, projection-provenance and recovery-isolation changes are integration/contention verified and covered by the recorded Docker rehearsal. See [current open findings](../review-response.md#current-open-findings) and [multi-node operations](multi-node.md) |

## 1. Security posture

The Compose stack is deliberately conservative:

- the published port binds to `127.0.0.1` by default;
- the container runs as UID 10001, not root;
- the root filesystem is read-only, with a small `/tmp` tmpfs;
- all Linux capabilities are dropped;
- `no-new-privileges` is enabled;
- the process receives `SIGTERM` and shuts down gracefully;
- logs are rotated by the Docker `json-file` driver.

For network access, put a TLS reverse proxy in front and keep the app bound to
loopback. Do not publish port 8787 directly to the internet.

## 2. Quick start

### 2.0 Prebuilt container image (GHCR)

Tagged releases publish a multi-architecture server image to GitHub Container
Registry for `linux/amd64` and `linux/arm64`, with OCI provenance and SBOM
attestations. Pin the release tag or digest instead of tracking `latest`:

```sh
cp secrets/owner_password.txt.example secrets/owner_password.txt
# edit secrets/owner_password.txt and set a strong password
export ION_OF_NOTES_IMAGE="ghcr.io/<owner>/ion-of-notes:v0.1.0"
docker compose pull
docker compose up -d --no-build
curl http://127.0.0.1:8787/health
curl http://127.0.0.1:8787/ready
```

For the production Caddy stack, put the same `ION_OF_NOTES_IMAGE` value in
`.env.prod` and run `docker compose -f compose.prod.yml --env-file .env.prod up -d --no-build`.
If GitHub Actions is unavailable, generate the release locally after
`sh scripts/quality.sh` and the Docker smoke tests:

```sh
docker buildx build --platform linux/amd64,linux/arm64 \
  -t ghcr.io/<owner>/ion-of-notes:v0.1.0 --push .
gh release create v0.1.0 --generate-notes
```

The existing release workflow records the pushed image digest in its run
summary. A local build should also attach `SHA256SUMS` and the platform
archives from `.github/workflows/release.yml`.

### 2.1 Build locally

```sh
cp secrets/owner_password.txt.example secrets/owner_password.txt
# edit secrets/owner_password.txt and set a strong password
docker compose up --build -d
docker compose ps
curl http://127.0.0.1:8787/health
curl http://127.0.0.1:8787/ready
```

Expected health body:

```json
{"data":"ok","error":null}
```

`/health` is the liveness probe. `/ready` is the readiness probe used by the
container smoke test and orchestration; both return `200` once the router is
serving.

The first SQLite run seeds the owner account from the Docker secret at
`/run/secrets/owner_password` (`ION_OF_NOTES_OWNER_PASSWORD_FILE`). The
account is seeded once; changing the secret later does not change an existing
password.

The image and Compose services set `ION_OF_NOTES_DATA_DIR=/data`. SQLite,
uploaded images/videos, media staging and remembered-session metadata therefore
live under the `ion-data` volume, not the read-only root filesystem. `/ready`
returns 503 if the upload directory is not writable or escapes the configured
data root.

To expose the server on a LAN or a reverse-proxy host, set the optional values
in `.env`:

```sh
ION_OF_NOTES_BIND=0.0.0.0
ION_OF_NOTES_PORT=8787
```

Only do this behind a firewall or a TLS proxy.

### 2.2 Production Compose with Caddy

```sh
cp .env.prod.example .env.prod
# set ION_OF_NOTES_DOMAIN and point DNS at the host
cp secrets/owner_password.txt.example secrets/owner_password.txt
docker compose -f compose.prod.yml --env-file .env.prod up -d --build
```

Caddy publishes 80/443 and obtains/renews certificates automatically; the app
is not published on a host port and is reached as `ion-of-notes:8787` on the
Compose network. Certificates and Caddy state live in the `caddy-data` and
`caddy-config` volumes.

- Public domain: `deploy/Caddyfile` uses `{$ION_OF_NOTES_DOMAIN}`.
- Local HTTPS test: set `ION_OF_NOTES_CADDYFILE=./deploy/Caddyfile.local` and
  `ION_OF_NOTES_DOMAIN=localhost`; Caddy uses its internal CA (`tls internal`).
- Daily online backup: add `--profile backup` and optionally set
  `ION_OF_NOTES_BACKUP_RETENTION_DAYS` (default 7). Each archive is a complete
  workspace bundle (`--backup-workspace`) containing a `VACUUM INTO` SQLite
  snapshot and the referenced immutable uploads; it is not a database-only
  SQLite copy. Archives land in `./backups`. A shared lock volume coordinates
  backup reads with physical upload deletion, so writers do not need to stop;
  the backup keeps `/data` read-only. The manifest and `COMMITTED` marker cover
  the bundle's integrity, not authenticity — protect the destination with
  permissions or encrypt it.

### 2.1 Offsite Restic/SFTP backup (spec 601)

The `backup` profile keeps local bundles. For an offsite copy, use the
dedicated `backup` Docker target and `restic-backup` service (profile
`restic`). The backup job runs outside the server process and never receives a
writable `/data` mount.

1. Create a restricted repository password file and SSH material under
   `secrets/`:

   ```sh
   printf '%s' "$(openssl rand -base64 32)" > secrets/restic_password
   chmod 600 secrets/restic_password
   cp ~/.ssh/ion_backup_key secrets/restic_ssh_key
   chmod 600 secrets/restic_ssh_key
   ssh-keyscan -H backup.example.com > secrets/known_hosts
   ```

   Initialize a **new** repository once with `restic init` using the selected RESTIC_REPOSITORY and RESTIC_PASSWORD_FILE. For an existing repository verify access with `restic snapshots`. Give UID 10001 access to the staging directory and secret files. New lock volumes inherit ownership from both images. Check existing volume ownership before upgrading.

2. Set `ION_OF_NOTES_RESTIC_REPOSITORY` (for example
   `sftp:backup@backup.example.com:/srv/restic/ion`) and optionally
   `ION_OF_NOTES_BACKUP_INTERVAL_SECS` (default `21600`, every 6 hours), then
   start the profile:

   ```sh
   docker compose -f compose.prod.yml --env-file .env.prod \
     --profile restic up -d --build restic-backup
   ```

3. For SFTP, configure the container's OpenSSH client through a mounted
   `ssh_config` or standard `~/.ssh/config` that pins `IdentityFile`,
   `UserKnownHostsFile` and `StrictHostKeyChecking yes`. Never use
   `StrictHostKeyChecking no`. `RESTIC_PASSWORD_FILE` is passed to Restic via
   environment, must be `chmod 600`, and its content is never printed.

4. The job uses `flock` so two runs cannot overlap, stages a private bundle,
   verifies `COMMITTED`/`manifest.json`, runs
   `restic backup --tag ion-of-notes --host <host>` and removes staging on
   success or failure. A failed loop iteration is logged and retried at the
   next interval.

For a local script run (with `restic` installed), test the job against a
temporary repository:

```sh
export RESTIC_REPOSITORY=/tmp/ion-restic-repo
export RESTIC_PASSWORD_FILE=$PWD/secrets/restic_password
ION_OF_NOTES_DATABASE=/tmp/ion/ion-of-notes.sqlite3 \
ION_OF_NOTES_UPLOADS=/tmp/ion/uploads \
ION_OF_NOTES_BACKUP_STAGING=/tmp/ion-staging \
bash scripts/backup-restic.sh --once
```

#### Retention, credential separation and immutability (spec 602)

The routine `backup-restic.sh` job only creates snapshots; it never invokes
`forget` or `prune`. Retention is a separate admin operation:

```sh
ION_OF_NOTES_RESTIC_ADMIN_REPOSITORY=sftp:admin@backup.example.com:/srv/restic/ion \
ION_OF_NOTES_RESTIC_ADMIN_PASSWORD_FILE=$PWD/secrets/restic_admin_password \
ION_OF_NOTES_RESTIC_SSH_COMMAND="ssh -F $PWD/secrets/restic_admin_ssh_config backup.example.com -s sftp" \
bash scripts/backup-restic-maintenance.sh
```

The maintenance script requires the explicit admin repository and password
variables, takes the same `flock` job lock as backups, runs a repository
integrity check (`ION_OF_NOTES_RESTIC_CHECK_SUBSET`, default `5%`) and then
keeps snapshots tagged `ion-of-notes` with these defaults (all configurable):

| Flag | Default |
| --- | --- |
| `--keep-last` | `1` |
| `--keep-daily` | `14` |
| `--keep-weekly` | `8` |
| `--keep-monthly` | `12` |
| `--keep-yearly` | `3` |

Additional configuration (spec 613) applies to `backup-restic.sh` and
`backup-restic-maintenance.sh`:

- `ION_OF_NOTES_BACKUP_TAG` (default `ion-of-notes`) sets the snapshot tag used
  by both backup and maintenance and by `--verify-restic-backup` snapshots.
- `ION_OF_NOTES_BACKUP_KEEP_HOURLY` (optional positive integer) adds
  `--keep-hourly`; `ION_OF_NOTES_BACKUP_KEEP_WITHIN` (optional duration such as
  `2w` or `30d`) adds `--keep-within`.
- `ION_OF_NOTES_RESTIC_DRY_RUN=1` adds `--dry-run` to maintenance `forget`
  (preview without applying retention).
- Existing knobs remain: `ION_OF_NOTES_BACKUP_INTERVAL_SECS`,
  `ION_OF_NOTES_BACKUP_KEEP_LAST/DAILY/WEEKLY/MONTHLY/YEARLY`,
  `ION_OF_NOTES_RESTIC_CHECK_SUBSET`, staging/job-lock paths and SFTP command.

Run it from a separate cron/systemd timer, typically weekly. In Compose the
same image contains `backup-restic-maintenance`; execute it on the host or as a
one-off container with admin-only secrets, never by giving the routine backup
job admin credentials. The snapshot interval remains every 6 hours by default.

SFTP conventional repositories do not enforce immutability: anyone with the
repository credentials can delete snapshots. Choose the destination according
to the threat model:

| Destination | Immutability / recommendation |
| --- | --- |
| SFTP on another host or NAS | Good for off-host copies; separate credentials and restricted account |
| SFTP on NAS with protected snapshots | Excellent; snapshots survive deletion by the server |
| `rest-server --append-only` | Excellent for append-only backup credentials; prune with separate admin access |
| Object storage with Object Lock/versioning | Excellent; retention lock plus separate prune credentials |
| Directory on the same server disk | Operational recovery only, not disaster protection |

Keep the Restic repository password and recovery material off the server (for
example in a password manager or offline copy). Losing it makes every snapshot
unreadable. Enable host-key checking for SFTP through an explicit
`ION_OF_NOTES_RESTIC_SSH_COMMAND` using `StrictHostKeyChecking yes` and a pinned
`known_hosts`; never disable host verification.

### 2.2 Automated restore drills and alerts (spec 603)

Running a backup is not evidence that it can be restored. Schedule
`ion-of-notes-server --verify-restic-backup` weekly (and optionally test an
older snapshot with `ION_OF_NOTES_RESTORE_DRILL_OFFSET=1` or a specific
`ION_OF_NOTES_RESTIC_SNAPSHOT`). The drill:

1. lists snapshots tagged `ion-of-notes` (newest by default);
2. restores the selected snapshot into a private temporary directory;
3. finds the bundle (`COMMITTED` + `manifest.json`), runs the complete
   `restore_workspace` verification into a fresh temporary directory and
   re-verifies the restored SQLite schema/revision and upload inventory;
4. removes every temporary directory, including on failure;
5. writes the result to `ION_OF_NOTES_BACKUP_STATUS_FILE` and Prometheus
   textfile metrics to `ION_OF_NOTES_BACKUP_METRICS_FILE` when configured.

Example with the backup image and a read-only restore secret:

```sh
docker run --rm --entrypoint ion-of-notes-server \
  --env RESTIC_REPOSITORY=sftp:backup@backup.example.com:/srv/restic/ion \
  --env RESTIC_PASSWORD_FILE=/run/secrets/restic_password \
  --env ION_OF_NOTES_BACKUP_STATUS_FILE=/backups/restore-drill.json \
  --env ION_OF_NOTES_BACKUP_METRICS_FILE=/backups/restore-drill.prom \
  -v "$PWD/backups:/backups" -v "$PWD/secrets:/run/secrets:ro" \
  ion-of-notes-backup:local --verify-restic-backup
```

Or from cron/systemd:

```sh
# Weekly at 04:30
30 4 * * 0  /usr/local/bin/ion-of-notes-server --verify-restic-backup
```

The status file contains `success`, `snapshot_id`, `schema_version`,
`workspace_revision`, `uploads`, `duration_ms`, `completed_at` and `error` when
failed. The Prometheus textfile exposes:

- `ion_of_notes_backup_restore_drill_success` (`1`/`0`);
- `ion_of_notes_backup_restore_drill_duration_seconds`;
- `ion_of_notes_backup_restore_drill_last_completed_timestamp_seconds`.

Alert when `success == 0`, when the last-completed timestamp is older than
twice the drill interval, or on a failed systemd unit (`OnFailure=`) / non-zero
cron exit. A non-zero exit and an error status are produced for Restic failure,
malformed snapshot JSON, missing snapshot ids or a corrupted/missing restored
database/upload. The status and metrics writes are private (`0600`) and atomic.

Caddy is the default because it handles ACME and WebSocket upgrades without
extra configuration. An nginx deployment can use `ion-of-notes:8787` as the
upstream and reuse the header rules in `deploy/Caddyfile.example`, but it needs
certbot/ACME and explicit `Upgrade`/`Connection` proxy headers.

## 3. TLS with Caddy

`deploy/Caddyfile.example` is a minimal reverse proxy with automatic
certificates:

```text
your.domain.example {
    encode zstd gzip
    reverse_proxy 127.0.0.1:8787
    header {
        Strict-Transport-Security "max-age=31536000; includeSubDomains"
        X-Content-Type-Options "nosniff"
        Referrer-Policy "no-referrer"
    }
}
```

Steps:

1. Copy the file to the Caddy configuration directory.
2. Replace `your.domain.example` with the public hostname.
3. Point DNS at the host and allow ports 80 and 443.
4. Reload Caddy and verify with `curl https://your.domain.example/health`.

If Caddy runs in the same Compose network instead of on the host, change the
upstream to the service name:

```text
reverse_proxy ion-of-notes:8787
```

The app itself does not terminate TLS; the proxy owns certificates and
redirects. Traefik, nginx and HAProxy work the same way with
`127.0.0.1:8787` (host) or `ion-of-notes:8787` (same Compose network) as the
upstream.

`compose.prod.yml` gives Caddy the fixed address `172.30.0.2` on the
`ion-internal` network and sets `ION_OF_NOTES_TRUSTED_PROXIES` to that address.
This keeps the login rate-limit bucket per visitor; if you replace Caddy or
change the network, update the variable to the proxy address (never `*` on a
public deployment).

## 4. Data volume and permissions

The named volume is `ion-of-notes-data` and is mounted at `/data`. It contains
`ion-of-notes.sqlite3`, which holds the workspace, collaboration state,
accounts and sessions.

Inspect it:

```sh
docker volume inspect ion-of-notes-data
docker compose exec ion-of-notes ls -la /data
```

If you replace the named volume with a bind mount, give UID/GID 10001 write
access:

```sh
sudo chown -R 10001:10001 ./data
```

The read-only root filesystem is intentional. The app writes only to `/data`
and `/tmp`; do not add writable paths unless a custom command needs them.

## 5. Backup and restore

### Cold backup (recommended)

Stop the stack so SQLite is quiescent, archive the volume with a temporary
Alpine container, then start it again:

```sh
docker compose stop
mkdir -p backups
docker run --rm \
  -v ion-of-notes-data:/data:ro \
  -v "$PWD/backups:/backups" \
  alpine:3.20 \
  tar czf "/backups/ion-of-notes-data-$(date +%F-%H%M%S).tgz" -C /data .
docker compose start
```

PowerShell:

```powershell
docker compose stop
New-Item -ItemType Directory -Force backups | Out-Null
$stamp = Get-Date -Format "yyyyMMdd-HHmmss"
docker run --rm -v ion-of-notes-data:/data:ro -v "${PWD}/backups:/backups" `
  alpine:3.20 tar czf "/backups/ion-of-notes-data-$stamp.tgz" -C /data .
docker compose start
```

Keep backups outside the host or in a separate backup volume, and test a
restore regularly.

### Restore

Restoring replaces the current volume contents. Stop the stack first:

```sh
docker compose down
docker run --rm \
  -v ion-of-notes-data:/data \
  -v "$PWD/backups:/backups" \
  alpine:3.20 \
  sh -c 'rm -rf /data/* && tar xzf /backups/ion-of-notes-data-YYYY-MM-DD-HHMMSS.tgz -C /data && chown -R 10001:10001 /data'
docker compose up -d
curl http://127.0.0.1:8787/health
```

Then open the workspace and confirm the expected pages are present.

After a manual restore Docker may warn that the volume was not created by
Compose. The warning is harmless: the volume name and data are correct.

### Hot SQLite backup (optional)

If you need a backup without stopping the service, use a SQLite client that
supports the online backup API. With a temporary Alpine container:

```sh
docker run --rm \
  -v ion-of-notes-data:/data:ro \
  -v "$PWD/backups:/backups" \
  alpine:3.20 \
  sh -c 'apk add --no-cache sqlite >/dev/null && sqlite3 /data/ion-of-notes.sqlite3 ".backup /backups/ion-of-notes.sqlite3"'
```

A cold volume archive is simpler and is the supported default.

## 6. Secrets

- Compose mounts `secrets/owner_password.txt` at
  `/run/secrets/owner_password` and sets
  `ION_OF_NOTES_OWNER_PASSWORD_FILE=/run/secrets/owner_password`. The value is
  not in the environment and does not appear in `docker inspect`.
- Keep `secrets/owner_password.txt` out of version control and restrict it:
  `chmod 600 secrets/owner_password.txt`. The repository ignores everything
  under `secrets/` except the `.example` file.
- `ION_OF_NOTES_OWNER_PASSWORD` remains the explicit fallback for
  `docker run` and local `--serve`; the environment variable takes precedence
  when both are set.
- Rotating the secret does not change an existing seeded account. Signed-in
  users can change their password in Account settings/browser UI, and the
  owner can reset a member password in People settings or the browser UI
  (spec-152); both revoke that member's sessions.

## 7. Upgrades and rollback

1. Take a backup (section 5).
2. Build or pull the new image.
3. Recreate the service and check health.

```sh
docker compose build --pull
docker compose up -d
docker compose ps
curl http://127.0.0.1:8787/health
docker compose logs --tail=100 ion-of-notes
```

The SQLite schema is migrated by the application on open. If an upgrade
fails, stop the stack, restore the backup volume, and start the previous image
tag. Keep the previous image available until the new one is verified.

## 8. Health, logs and troubleshooting

```sh
docker compose ps
docker inspect --format '{{.State.Health.Status}}' app-ion-of-notes-1
docker compose logs -f ion-of-notes
```

- `health: starting` means the start period has not elapsed yet; check logs.
- `permission denied` on `/data` means a bind mount is not owned by UID 10001.
- `read-only file system` means a custom command writes outside `/data` or
  `/tmp`; add a tmpfs only if you understand the path.
- Owner-password errors mean `secrets/owner_password.txt` is missing or empty,
  or the `ION_OF_NOTES_OWNER_PASSWORD` fallback is unset.
- Set `RUST_LOG=debug` temporarily for more detail; revert to `info` afterward.
- `GET /metrics` exposes `ion_of_notes_up`, `ion_of_notes_uptime_seconds`,
  `ion_of_notes_http_requests_total` and the webhook pending/dead-letter/
  delivery series in Prometheus text format. Keep it behind the proxy if
  request volume is sensitive.
- The webhook worker runs every `ION_OF_NOTES_WEBHOOK_INTERVAL_SECS` seconds
  (default 30); the outbox and delivery log are persisted in SQLite.
- `GET /` and `/admin` serve the minimal administrative portal (login/register, account/admin; the web document editor was retired in spec 0667)
  search, passwords) from the same origin with `default-src 'self'`. It uses
  Bearer tokens in `sessionStorage`; the proxy needs no extra configuration.
  Real-time WebSockets are not wired into the browser UI yet.

## 9. Multi-arch images

`docker-bake.hcl` defines the `linux/amd64` and `linux/arm64` target. Validate
the definition with:

```sh
docker buildx bake --print server
```

Build and push both architectures with:

```sh
docker buildx build \
  --platform linux/amd64,linux/arm64 \
  -t registry.example/ion-of-notes-server:1.0.0 \
  --push .
```

The build compiles the server-only binary with `--no-default-features`; no
eframe/egui/wgpu is included. Cross-architecture builds are slower because
`rusqlite` bundles and compiles SQLite for each target; native builders are
faster.

## 10. Security checklist

- [ ] `secrets/owner_password.txt` is strong and stored outside git.
- [ ] The secret file is `chmod 600` and not committed.
- [ ] The app is bound to `127.0.0.1` or a private network.
- [ ] A TLS reverse proxy terminates public traffic.
- [ ] Port 8787 is not exposed directly to the internet.
- [ ] Backups run on a schedule and restores are tested.
- [ ] The image is rebuilt for security updates and dependencies are reviewed.
- [ ] Base images and CI actions stay pinned; Renovate update PRs are reviewed.
- [ ] Log rotation and host disk monitoring are in place.
- [ ] The container remains non-root with `cap_drop: [ALL]` and
      `no-new-privileges`.

## 11. Tagged releases

Pushing a `v*` tag runs `.github/workflows/release.yml`. It publishes:

- `ion-of-notes-server-<tag>-x86_64-unknown-linux-gnu.tar.gz`;
- `ion-of-notes-<tag>-x86_64-pc-windows-msvc.zip`;
- `ion-of-notes-server-<tag>-x86_64-pc-windows-msvc.zip`;
- `SHA256SUMS` (published by a final job that waits for both platforms).

The workflow builds with `--locked` and uses `gh release upload --clobber`, so a
re-run replaces the same asset names. Verify a download with
`sha256sum -c SHA256SUMS`. Signing (Sigstore/cosign), macOS bundles and
installers remain separate packaging work. For the container path, use
`compose.yml` or `compose.prod.yml` as described above.

## 12. Optional PostgreSQL and Redis

Build the headless server with the optional adapters:

```sh
cargo build --release --no-default-features --features postgres,redis --bin ion-of-notes-server
```

Then set:

- `ION_OF_NOTES_POSTGRES_URL` switches workspace, collaboration and auth to
  PostgreSQL. An empty database is seeded from the JSON documents and the
  configured owner password; tables are created idempotently. Optional
  `ION_OF_NOTES_CLUSTER_PUBLICATION_RETENTION_MS` sets the durable publication
  identity retry horizon (default 7 days; keep it above the outbox retry
  window).
- `ION_OF_NOTES_REDIS_URL` switches the shared rate limiter to Redis on any
  backend.

Without the features the variables are ignored. SQLite remains the default
zero-service store. Single-node PostgreSQL/Redis remains single-process for
realtime fan-out. For `ION_OF_NOTES_DEPLOYMENT_MODE=multi-node-self-hosted`,
both features are required together with `ION_OF_NOTES_NODE_ID`, shared
media/realtime/worker declarations, PostgreSQL and a Redis URL; the startup
composition attaches PostgreSQL shared coordination adapters and optional
`ION_OF_NOTES_SHARED_CONTENT_DIR` shared filesystem content storage. See the
[multi-node guide](multi-node.md). `compose.external.yml` and
`scripts/smoke-external.ps1` override the image's default SQLite `--database`
command with `--serve 0.0.0.0:8787` so the PostgreSQL URL is selected without
a conflicting database argument. The 2026-12-21 operational runs passed the
adapter tests, external image `/ready` check, the Docker backup/restore
rehearsal and rolling migration rehearsal in
`scripts/smoke-rolling-migration.ps1` (specs 471, 473-474, 496, 501, 538; last
recorded schema 6→16 on 2026-12-27 at commit `850af42`, PostgreSQL 16.16,
Redis 7.4.12, artifact `target/rolling-migration/summary.json`, with
retained/late legacy publication recovery, mixed-version writes/media/CRDT,
blocked old-schema write rollback and old-image guard). The script derives the
current version from source (now schema 16); schema 12-16 migration shapes are
integration verified and covered by the recorded Docker rehearsal.

### Mixed-version compatibility and verification boundaries (spec 523)

- **Supported writer window:** schema-v8/v9 publication writers receive a valid
  v12 timestamp default; schema-v7/v8 event writers are captured by the v13
  identity trigger even without touching the identity table; pending
  publications stay protected and events evicted before migration use the
  documented republish-once policy (ADR-026, specs 507-508, 518).
- **Restart refusal:** an old image cannot restart against a newer schema and
  fails closed with a newer-schema error. Rolling deployment replaces old nodes
  in order; do not restart an old image on the migrated database.
- **Verification levels:** schema 12-16 migration shapes, contention timing and
  mixed-version publication are integration verified and covered by the last
  recorded full Docker rolling rehearsal schema 6→16 (2026-12-27, commit
  `850af42`, PostgreSQL 16.16, Redis 7.4.12, artifact
  `target/rolling-migration/summary.json`).
- **Residual product limits:** see
  [current open findings](../review-response.md#current-open-findings) for
  physical Android checks and the documented opt-out adapter/truly-new-block
  boundaries; shipped PostgreSQL/SQLite projections use page deltas, full
  snapshots reuse equal baseline block JSON, and CRDT history uses generation
  reset checkpoints.

## 13. Optional email notifications

Select an explicit provider and sender on the authenticated server:
`ION_OF_NOTES_EMAIL_PROVIDER=resend` (with `RESEND_API_KEY` or
`RESEND_API_KEY_FILE`) or `ION_OF_NOTES_EMAIL_PROVIDER=smtp`, plus
`ION_OF_NOTES_EMAIL_FROM`. Restart the server. Each user can then opt in under
**Settings → Notifications → Replies and mentions**. Their account email
receives a generic alert when another member mentions them or replies to one
of their discussions. The provider receives the address and generic message.

With `ION_OF_NOTES_EMAIL_PROVIDER=resend`, set `RESEND_API_KEY` in the server's
secret environment (or `RESEND_API_KEY_FILE` to read a mounted secret) and
`ION_OF_NOTES_EMAIL_FROM` to a sender on a verified Resend domain.

With `ION_OF_NOTES_EMAIL_PROVIDER=smtp`, set the authenticated submission relay:

- `ION_OF_NOTES_SMTP_HOST`, `ION_OF_NOTES_SMTP_PORT`, `ION_OF_NOTES_SMTP_USERNAME`
  and `ION_OF_NOTES_SMTP_PASSWORD` (or `ION_OF_NOTES_SMTP_PASSWORD_FILE`);
- `ION_OF_NOTES_SMTP_SECURITY` = `starttls` (default, port 587) or `implicit`
  (port 465), with certificate validation against the system trust roots;
- `ION_OF_NOTES_SMTP_EHLO` optional EHLO name (default `localhost`);
- `ION_OF_NOTES_SMTP_INSECURE=1` with `ION_OF_NOTES_SMTP_SECURITY=plain` is an
  explicit development-only override for a plaintext local test relay.
  SMTP sends to the configured relay; direct recipient-MX delivery on port 25 is
  not performed. Configure SPF/DKIM/DMARC on the relay yourself.

The server sends individual alerts through a bounded in-memory queue.
Queue overflow, provider errors and process shutdown can drop an alert.
Comment creation remains independent of email delivery. See the
[Resend send-email API](https://resend.com/docs/api-reference/emails/send-email).

For Compose, store the key in the ignored file `secrets/resend_api_key.txt`.
The file must be readable by the app's UID 10001 inside the Linux container.
Set `ION_OF_NOTES_EMAIL_FROM` in the environment file used by the stack and
include the email override when starting or updating the server.

```sh
docker compose -f compose.yml -f compose.email.yml up -d --build
docker compose --env-file .env.prod -f compose.prod.yml -f compose.email.yml up -d --build
```

Use **Settings → Notifications → Test email delivery** on desktop or
**Send test email** in the browser client to check the configured sender.
Actionable account links (email verification and self-service password reset)
use `ION_OF_NOTES_PUBLIC_URL` as their base URL; configure it to the public
HTTPS origin of the deployment (for example `https://notes.example.com`).
The test goes to the signed-in account address. Provider acceptance confirms
the API request, and arrival can be checked in the recipient's inbox. Use a
member account registered with a real inbox. The seeded
`owner@workspace.local` address is for local administration. Resend's
`onboarding@resend.dev` sender can only reach the email address of the Resend
account. Use a [verified Resend domain](https://resend.com/docs/knowledge-base/403-error-resend-dev-domain)
for other workspace members.

**Workspace digest** is a separate account preference in Notifications and
in the browser client. On Mondays at 08:00 UTC, it summarizes the number of
distinct readable pages changed by other members in the retained sync history.
Empty weeks generate no email. The provider receives a count and the account
address. The server saves pending digests and retries temporary failures for up
to 23 hours with the same [Resend idempotency key](https://resend.com/docs/dashboard/emails/idempotency-keys).
Run the email worker on one server instance per workspace. In a multi-instance
deployment, set the Resend credentials only on that instance.

## 14. Optional browser push

Generate a VAPID key pair once with a compatible Web Push utility such as
`npx web-push generate-vapid-keys --json`. Store the private Base64URL key
in an owner-readable file and point `ION_OF_NOTES_VAPID_KEY_FILE` at it.
Set `ION_OF_NOTES_VAPID_SUBJECT` to an operator contact such as
`mailto:admin@example.com`. Keep the same key across restarts.

Browser push and PWA installation were retired with the web editor (spec 0668); use native clients for editing and notifications outside email.
Use Add to Home Screen on iOS or iPadOS and enable notifications from the
installed web app. The service worker can display workspace alerts while the
page is closed, subject to the browser and operating system's permissions.
Alerts contain generic text and require a live account session. Delivery is
best effort. [Web Push on iOS and iPadOS](https://webkit.org/blog/13878/web-push-for-web-apps-on-ios-and-ipados/)

## PostgreSQL and Redis connection pools

The optional PostgreSQL and Redis adapters use a bounded lazy pool (src/store/pool.rs) instead of a single mutex-wrapped connection. Configure ION_OF_NOTES_POSTGRES_POOL_SIZE or ION_OF_NOTES_REDIS_POOL_SIZE (1-64, default 8); acquisition waits at most 5 seconds and returns a typed timeout error. PostgreSQL connections use bounded connect/TCP-user timeouts and Redis connections bounded read/write timeouts; closed pooled connections are discarded after an outage. Docker is available locally for opt-in integration tests (`tests/postgres_store.rs`, `tests/redis_limits.rs`, `tests/multi_node_postgres/`) and benchmarks (`tests/postgres_perf.rs`).


## Release preflight and backup/restore rehearsal (spec-367)

Before a production rollout run the configuration preflight (ops::preflight_config) and require explicit owner credentials, an HTTPS public URL (loopback HTTP only for local development), valid optional email settings and IP-only trusted proxies. The checklist includes secrets files, TLS/reverse proxy, /ready and /metrics, and the adapter integration CI job.

The container CI job runs the complete disaster-recovery rehearsal on pull
requests, pushes and a weekly schedule. The release assurance matrix also runs
it before publishing release assets. Run it locally with Docker and Python 3
using `pwsh -File scripts/smoke-backup-restore.ps1` or
`bash scripts/smoke-backup-restore.sh`. To use an already built image, pass
`-Image <image> -SkipBuild` in PowerShell or `<image> --skip-build` in Bash.
The rehearsal exits unsuccessfully when Docker is unavailable.

The rehearsal creates two accounts, a shared page with historical revisions,
a comment, a database, an image and a video. It backs up the stopped server
and removes the source volume. It checks that corrupt SQLite and missing media
leave no restore target, then recovers into a fresh volume. The recovered
server serves the data and media bytes, honors the original share and accepts
login for both accounts. A post-recovery edit and the media survive another
restart, and a new backup includes both. The script cleans up its disposable
container and volumes.

### Operational commands (headless server binary)

```sh
ion-of-notes-server --preflight
ion-of-notes-server --backup /data/ion-of-notes.sqlite3 /backups/ion-of-notes.sqlite3
ion-of-notes-server --restore /backups/ion-of-notes.sqlite3 /data-restored/ion-of-notes.sqlite3
```

- `--preflight` reads the process environment, checks owner credentials,
  password-file readability (and `0600` on Unix), HTTPS public URL, optional
  email settings and trusted proxy IPs, prints only setting names/errors and
  exits non-zero on failure.
- `--backup` uses SQLite `VACUUM INTO` and refuses to overwrite an existing
  destination; stop the server or use the online backup profile for a live
  snapshot.
- `--restore` reads a standalone backup file and verifies the staged copy
  over a read-only SQLite connection. It checks database integrity, schema
  compatibility and the saved page and block hierarchy. It publishes the
  verified file to a **fresh** path on a filesystem that supports hard links.
  For backups referencing external uploads, use `--restore-workspace` with a
  complete bundle.

### Complete SQLite workspace backup

Use a workspace bundle when recovering a server that accepts file or video
uploads. The SQLite-only commands and hot backup profile cover the database
snapshot. The complete bundle also includes the bytes of every completed
upload referenced by that snapshot. Embedded images are already in SQLite.

Stop all server processes and upload writers before creating a bundle. Pass
the running server's actual upload directory. With `ION_OF_NOTES_DATA_DIR=/data`,
the default upload directory is `/data/ion-of-notes/uploads`.

```sh
ion-of-notes-server --backup-workspace /data/ion-of-notes.sqlite3 /data/ion-of-notes/uploads /backups/workspace
ion-of-notes-server --restore-workspace /backups/workspace /data-restored/ion-of-notes
ION_OF_NOTES_DATA_DIR=/data-restored ion-of-notes-server --serve 127.0.0.1:8787 --database /data-restored/ion-of-notes/database.sqlite3
```

Use destinations that do not exist and start the restored server after the
restore command succeeds. The bundle contains `manifest.json`,
`database.sqlite3` and `uploads/`. The manifest records the format version,
SQLite schema version, workspace revision, capture time, sizes and SHA-256
digests. Restore checks the backup's application data and the files recorded
in the manifest before publishing. Use a compatible server for an older or
newer schema.
An interrupted process can leave an incomplete directory. Use a fresh target
for a retry and remove abandoned outputs after verifying their contents.

Keep the backup and restore directories accessible only to their operators
and the restored server account. They contain workspace data, account records
and the uploaded file bytes. Preserve deployment configuration and secrets
separately when migrating to another host.

The operational checklist and its manual/automated status:

| Item | Status | Command / note |
| --- | --- | --- |
| Owner password/secret present and strong | automated | `--preflight`, `tests/release.rs` |
| Secret file permissions | semi-automated | `--preflight` checks `0600` on Unix; Windows ACL is a manual check |
| HTTPS public URL / trusted proxies | automated | `--preflight`, `tests/release.rs` |
| Optional email configuration | automated | `--preflight` |
| SQLite consistent backup + verified restore | automated | `--backup`/`--restore`, `tests/release.rs` |
| Whole SQLite workspace with upload bodies | integration verified | `--backup-workspace`/`--restore-workspace`, `tests/release.rs` |
| Docker volume backup/restore rehearsal | automated | `scripts/smoke-backup-restore.*`, CI `container` job, release assurance |
| TLS reverse proxy / certificate renewal | manual | Compose/Caddy `docs/operations/deployment.md` §2-4 |
| `/health`, `/ready`, `/metrics` | automated | `tests/web.rs`, `scripts/smoke-server.ps1` |
| PostgreSQL/Redis integration | automated (opt-in CI) | `scripts/smoke-external.ps1`, CI `adapters` job |
| Multi-node container rehearsal | automated (Docker) | `scripts/smoke-multi-node.ps1` (spec 473) |
| PostgreSQL amplification matrix | opt-in benchmark (`ION_OF_NOTES_POSTGRES_PERF=1`) | `tests/postgres_perf.rs` (spec 495) |
| Rolling migration rehearsal | opt-in (Docker + previous git revision) | `scripts/smoke-rolling-migration.ps1` (specs 474, 496, 501, 538, 556, 557; last recorded schema 6→16 on 2026-12-27, commit `850af42`, PostgreSQL 16.16, Redis 7.4.12, `target/rolling-migration/summary.json`) |

## Native Windows and Linux server

Opening the server address in a browser shows the administrative portal; document editing is native-client only.

Build a native server on its target OS with
`cargo build --locked --release --no-default-features --features native-tray --bin ion-of-notes-server`.
Start it with `ion-of-notes-server --serve 127.0.0.1:8787 --tray`.
The tray offers server administration, restart and shutdown. Administration
opens a local page with links to the workspace, health, readiness and metrics.
The server drains the HTTP listener on shutdown and binds again on restart.
Linux requires a session D-Bus and a StatusNotifierItem tray host.
Native release packages include tray support. The same packages run as
services when started without `--tray`.

For a headless server, omit the `--tray` flag and the `native-tray` build
feature. Explicit `ION_OF_NOTES_DATA_DIR` settings remain suitable for
services, containers and portable installs. The app uses an `ion-of-notes`
subdirectory under that root.


Run `bash scripts/smoke-images.sh` on a Docker host to verify the default runtime and separate backup target.

### Snapshot grouping

Set a stable, installation-specific ION_OF_NOTES_BACKUP_HOST and a distinct
ION_OF_NOTES_BACKUP_TAG when sharing repositories. Use the same tag for
maintenance and drills. Retention groups by host and tags because each staged
bundle has a new path. Preview old groups with dry run before enabling prune.
Run `bash scripts/smoke-retention.sh` with local Restic for a disposable dry run.

Use the same ION_OF_NOTES_BACKUP_JOB_LOCK_FILE for maintenance and backup. Loop mode releases it after each attempt before sleeping.

### Local deployment rehearsal

Build the debug server with `cargo build --locked --bin ion-of-notes-server`.
Run `bash scripts/smoke-images.sh` to build and probe the server and backup
targets. Set ION_SMOKE_IMAGE to reuse a previously built pair (latest and
backup tags). Run `bash scripts/smoke-recovery.sh` on Linux with Docker,
Restic and OpenSSH's sftp-server (override SFTP_SERVER for another location).
The script uses the local SFTP subsystem over pipes, a disposable SQLite
profile and an isolated PostgreSQL 16 container. It exercises recovery and
compares the restored row and media. Remote SSH host authentication, network
failover and object retention require separate operator checks.
