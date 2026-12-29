# Client distribution and administrative portal policy (spec 0669)

ion-of-notes is a **native-first, self-hosted** product. Document editing,
search, uploads, CRDT collaboration and end-to-end encryption belong to
trusted native clients distributed separately from the data server.

## Platform roles

| Platform | Role |
| --- | --- |
| Windows desktop (Rust/egui) | Full client, including E2EE and MLS sharing |
| Linux desktop (Rust/egui) | Full client, including E2EE and MLS sharing |
| macOS desktop (Rust/egui) | Full client where built and validated by the operator |
| Android (native Rust) | Native client with progressive E2EE support |
| iOS | Future possibility; not currently shipped |
| Browser | Administrative portal and account/authentication access only |
| Server | Persistence, authorization, sync, administration, backup and recovery |

## Browser portal boundary

The server serves the same-origin minimal portal at `/`, `/account`, `/admin`,
`/download`, `/invite`, `/auth/verify-email` and `/auth/reset-password`.
`/app` redirects to `/admin`. The portal supports login/register by invitation,
email verification, password reset, account/profile/password/session
management, member/invitation administration, server status links and
read-only encrypted-device metadata.

The browser **does not** edit or search documents, upload page content, expose
recovery or private keys, decrypt E2EE pages, approve devices, confirm pairing
codes, export plaintext or mutate MLS groups. Legacy PWA manifest, service
worker, browser push API and web document editor were removed (specs
0667–0668).

## Distribution rules

1. Ship native clients independently from the data server; do not reintroduce
   a server-delivered editing client under the same trust boundary.
2. Sign and archive desktop/server artifacts in the release workflow; keep
   native Android builds in the Android pipeline. Operators choose their
   download location and may link it from `/download`.
3. E2EE recovery requires native trusted devices or the recovery key; server
   backups alone do not recover MLS shared pages (see `docs/security/e2ee.md`).
4. Production E2EE is supported by project decision with the README
   disclaimer; independent third-party cryptographic audit and operational
   recovery drills remain outstanding verification work (spec 0670).
