# Spec 309 — External stores in container deployments

Make the existing PostgreSQL persistence and Redis workspace rate-limit
adapters available to self-hosted container operators. Keep the default
SQLite image profile and existing container hardening.

Given operator-provisioned PostgreSQL and Redis endpoints, when the operator
adds the external stores Compose override, then the server-only image is built
with the external feature and the application receives both connection URLs.

Guard the Compose and Dockerfile wiring in the deployment suite. Extend
`pwsh -File scripts/powershell/smoke-external.ps1` to check readiness from the external
container image. The smoke test is opt-in because it needs Docker and
disposable services.
