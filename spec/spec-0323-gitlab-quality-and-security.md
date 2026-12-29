# Spec 323 - GitLab quality and security

Restore the GitLab quality and security jobs using the supplied job logs.
The quality log shows Markdown findings under the project-local Cargo cache.
The security log reports RUSTSEC-2026-0187, RUSTSEC-2026-0194 and
RUSTSEC-2026-0195 for the PDF and XML import dependencies.

## Acceptance criteria

- Given a repository checkout with dependency Markdown under the GitLab Cargo
  cache, when the documentation gate runs, then it checks repository Markdown
  and skips cached dependencies.
- Given the updated lockfile, when the security job runs Cargo Audit, then
  none of the three reported vulnerabilities is present in the dependency graph.
- Given valid PDF, DOCX and EPUB documents, when the desktop imports them, then
  it still extracts the supported content.

## Test scenarios and plan

1. Run the documentation test with an invalid Markdown file in the Cargo cache
   before and after correcting the scan.
2. Upgrade the import dependencies and verify the resolved versions and
   advisory audit. Run the existing document import tests.
3. Run the quality gate and release build using the GitLab Linux image when
   the Docker engine is reachable.

The cache fixture exercises the filesystem seam directly. The existing
document import integration tests exercise the dependency upgrades.

## Reproduction

With a Markdown file linking to a missing path under
`.cargo/registry/spec-323-fixture/`, the original
`cargo test --locked --no-default-features --test docs` fails and reports
the cached file. The upgraded XML crate also exposed a changed text decoding
signature and a deprecated attribute decoding method when compiling the
existing `workspace_import` integration tests.

## Verification

- The Rust and PowerShell Markdown checks pass with invalid links, tables
  and Mermaid under the cache. The Windows and Linux document import suites
  each pass all four tests.
- The PowerShell link checker still reports the broken link when the fixture
  is in repository Markdown outside the cache.
- The full Windows `cargo test --locked` run passes all 621 tests.
- The GitLab Linux image passes both Clippy runs and all 587 tests in
  `scripts/powershell/quality.ps1`, followed by the Markdown checks and
  `cargo build --release --locked`.
- Cargo Audit 0.23.0 in the GitLab Linux image reports three vulnerabilities
  for the original lockfile and succeeds for the updated lockfile. Ten
  non-blocking warnings remain.
