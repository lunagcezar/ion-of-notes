# Dogfooding runbook and conlang workspace

This guide is the operational cycle for using ion-of-notes daily on a real
project (a conlang) while turning findings into specs. It is deliberately
single-node: the goal is to discover product gaps, not to rehearse distributed
failures. The complete workspace backup is the safety boundary.

## 1. Infrastructure

Use a pinned server image from GHCR or a locally built image, SQLite, and one
persistent data volume:

```sh
cp secrets/owner_password.txt.example secrets/owner_password.txt
# set a strong owner password
export ION_OF_NOTES_IMAGE="ghcr.io/<owner>/ion-of-notes:v0.1.0"
docker compose pull
docker compose up -d --no-build
```

Create one account for each person in the workspace. Keep the server version
fixed during the trial; do not update automatically from every commit. Put the
Docker host behind a TLS reverse proxy before using it over a LAN or the
internet, as described in [deployment](deployment.md).

## 2. Backup, export and restore

A database-only copy is not a complete backup: uploads live in the same data
root. Use the complete workspace bundle and restore it into a fresh directory
or volume before trusting it.

```sh
# Backup the SQLite database and upload bodies into a fresh bundle.
ion-of-notes-server --backup-workspace \
  /data/ion-of-notes.sqlite3 /data/ion-of-notes/uploads /backups/workspace

# Verify recovery into a fresh destination (never over the live data).
ion-of-notes-server --restore-workspace /backups/workspace /data-restored/ion-of-notes
```

With the production Compose backup profile, archive bundles land in
`./backups`; the development stack can run the same command from a one-off
container. For an exact point-in-time snapshot, quiesce writes first. Keep at
least one copy off the server, and export readable content periodically as an
independent portability copy using the workspace export (`GET /api/v2/export`
or the app's import/export surface). Markdown export does not include uploaded
media, so keep the complete bundle too.

Test the restore once before week 3:

1. Stop writes or create a bundle during a quiet period.
2. Restore with `--restore-workspace` into a fresh directory or volume.
3. Start a server on a different port pointing at the restored directory.
4. Log in as each account and verify pages, collaborators, history and an
   uploaded image/video.
5. Remove the restored test instance; never test destructive steps against the
   live workspace.

### Desktop local profile

The desktop local profile stores `ion-of-notes.sqlite3` under its platform
data directory. Back up that directory while the app is closed. If SQLite
rejects the database, export any temporary edits and choose **Start a new local
profile** to write to the separate `recovered-local` directory. Keep the
original database and its `uploads` directory together for a recovery attempt.
The self-hosted server workspace above is the authoritative copy for the
dogfooding trial.

### Disposable workspace rule

All reconnect, conflict, migration and restore experiments run in a disposable
copy of the workspace. Keep the conlang workspace free of deliberately
destructive tests, and never point two servers at the same live SQLite file.

## 3. Conlang workspace

Create a workspace named **Projeto Conlang** with these pages:

- **Gramática**: Fonologia e fonotática, Morfologia, Sintaxe, Semântica.
- **Léxico**: Vocabulário, Raízes etimológicas, Expressões idiomáticas.
- **Sistema de escrita**: Alfabeto, Ortografia, Evolução da escrita.
- **Corpus**: Textos traduzidos, Exemplos de frases, Diálogos.
- **Worldbuilding**: Cultura, História, Variações dialetais.
- **Desenvolvimento**: Decisões linguísticas, Pendências, Changelog da língua.

Use a database for **Vocabulário** with typed properties (word, translation,
part of speech, status, notes, date, relation to a root) and link roots,
examples and grammar rules with relations. Include IPA characters and the
constructed script in documents and uploaded images so Unicode, font fallback,
cursor placement and image rendering are exercised naturally.

## 4. Four-week cycle

**Week 1 — daily use.** Create the two accounts and the workspace. Record
grammar and vocabulary every day. Restart the server and verify persistence.
Note slow or confusing interactions in the log below.

**Week 2 — collaboration.** Edit the same pages simultaneously from desktop
clients, use comments and sharing, and access the workspace from Android and
the browser where available. Record selection, presence and conflict issues.

**Week 3 — resilience.** In a disposable copy, force a reconnect, restore
history, run the complete backup and restore rehearsal above, and check media
after recovery. Confirm the live workspace was untouched.

**Week 4 — triage.** Classify every finding by impact: data loss, blocker,
daily friction, or nice-to-have. Turn each confirmed finding into a numbered
spec with a failing regression test before implementation. Fix the highest
impact items first, then repeat the cycle.

## 5. Dogfooding log template

Keep a short appended log during the trial:

```text
Date | Workspace/page | Action | Expected | Observed | Severity | Repro | Spec
```

Severity order is data loss, blocked task, repeated friction, then polish.
Include the app version, server image tag and whether the client was desktop,
browser or Android. If something cannot be reproduced, record the evidence
before closing it as environment-specific.
