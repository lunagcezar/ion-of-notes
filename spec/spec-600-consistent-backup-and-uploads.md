# Spec 600 — Consistent online backup of SQLite and uploads

## Scope and evidence

`workspace_bundle::backup_workspace` takes a `VACUUM INTO` SQLite snapshot and
then copies referenced upload files. The compose backup profile runs while the
server is online, but uploads had no durability barrier, no immutable publication
rule and no coordination with physical deletion. This spec makes the online
bundle internally consistent without stopping workspace writers.

## Acceptance and tests

- Given a completed upload, then its bytes are flushed and the containing
  directory is synced before the database records `Uploaded`; once recorded it
  is treated as immutable.
- Given a running backup, then it holds a shared lock on the upload storage; a
  concurrent physical deletion/prune that needs the exclusive lock waits until
  the snapshot and upload copy complete.
- Given an exclusive storage lock held by an operator or prune, then a backup
  waits instead of copying files concurrently with deletion.
- Given a successful backup with concurrent workspace writes after the SQLite
  snapshot, then the bundle contains exactly the database snapshot's referenced
  upload files and every manifest hash/size matches.
- Given a missing or changed upload referenced by the snapshot, then backup
  fails closed, publishes no `COMMITTED` bundle and removes only its own
  staging directory.
- Given the production compose profile, then the server and backup service share
  a writable lock location while the backup keeps read-only access to `/data`;
  documentation no longer describes the bundle as online best-effort.

## Test scenarios

- Backup process/thread blocks while an exclusive file lock on the upload
  storage lock is held, then succeeds after release.
- Upload prune blocks while a shared lock is held, then removes the expired file
  after release.
- Existing complete bundle and restore tests remain green.

## Plan

Add a cross-process upload storage lock module (`std::fs::File` locks), use a
shared lock around snapshot+upload copy and an exclusive lock around physical
upload deletion, fsync upload temp files/directories, wire the lock path through
`ION_OF_NOTES_BACKUP_LOCK_FILE` and Compose, document the online consistency
contract, and cover lock/order/consistency behavior in `tests/release.rs`.
