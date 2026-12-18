# Spec 324 - RustSec dependency maintenance

> **Update (2026-12-18):** Spec 326 removed the vendored Yrs copy and returned
> to crates.io `yrs` 0.28.2 with a documented `RUSTSEC-2026-0215` exception
> tracked in upstream issue #755. Spec 327 removed the nexaccess Git override
> and its notice copies, returning `accesskit_unix` to crates.io with the three
> informational zbus 5 exceptions tracked upstream in issue #881. The vendor
> notes below are historical.

Address the advisory warnings observed after spec 323. Use the Cargo Audit
output from the GitLab Linux image and the locked dependency graph as evidence.

## Acceptance criteria

- Given supported stored timestamps, session expiry rules and time zone
  preferences, when the application switches date libraries, then it
  preserves the wire format, old inputs and visible date calculations.
- Given the existing locale files and emoji catalog, when dependencies
  change, then translations, categories and Portuguese emoji names work.
- Given a supported image, PDF or collaborative document and a Linux screen
  reader, when transitive dependencies change, then the existing features
  continue working through their standard entry points.
- Given the updated dependency graph, when Cargo Audit checks it, then
  all ten advisory IDs are absent and the audit succeeds with warnings denied.

## Test scenarios and plan

1. Capture the original audit and enumerate each reported crate's parents.
2. Check persisted timestamp and time zone compatibility, including old
   timestamps, offsets and daylight saving boundaries. Run the calendar,
   authentication, notification and webhook suites.
3. Run locale and emoji picker tests, and exercise AVIF import with a small
   fixture if the decoder changes.
4. Check released upstream dependency upgrades before evaluating changes to
   collaborative editing, PDF extraction and Linux accessibility.
5. Run the quality gate and audit using the GitLab Linux image.

## Dependency changes

- Jiff replaces Chrono and chrono-tz. Existing UTC timestamp strings retain
  their numeric offset and fractional precision. Existing named device time
  zone settings retain their serialized representation.
- Rust I18n uses the maintained Serde Saphyr YAML parser. Bundled emoji
  annotations preserve the existing dataset without the old PHF and rand.
- The AVIF decoder replaces the unused encoder and enforces a pixel budget.
  A valid AVIF fixture failed before this change because the previous feature
  enabled encoding only.
- Lopdf 0.48 extracts PDF text with a decompression limit. Wayland keeps its
  frame support without a native title font. The pinned nexaccess Unix
  adapter keeps the AT-SPI bridge and uses zbus 6.
- Yrs 0.28.2 is vendored with its MIT license and a change from smallstr to
  compact_str. A Unicode text update recorded against the registry package
  must decode and produce the same bytes with the vendored package.
  The server container copies the vendored source into the build stage.
  The published image smoke test covers starting that built server and
  persisting a page across a restart.

## Audit evidence

The original lockfile failed `cargo audit --deny warnings` for the following
advisories:

| Crate or subsystem | Advisory IDs |
| --- | --- |
| Chrono and chrono-tz | RUSTSEC-2026-0543, RUSTSEC-2026-0555 |
| AVIF macro dependency | RUSTSEC-2024-0436 |
| Yrs string dependency | RUSTSEC-2026-0215 |
| PDF and Wayland title font parser | RUSTSEC-2026-0192 |
| Locale YAML parser | RUSTSEC-2024-0449 |
| AT-SPI bridge | RUSTSEC-2026-0370, RUSTSEC-2026-0371, RUSTSEC-2026-0372 |
| Emoji lookup's rand 0.7 | RUSTSEC-2026-0097 |

The updated lockfile passed the same command using Cargo Audit 0.23.0 and the
GitLab Linux image. The scan reported zero vulnerabilities and zero warnings.
The GitLab security job now runs the strict command and installs the Cargo
Audit 0.23.0 release binary after SHA-256 verification so the installation
itself does not report yanked transitive crates.

## Runtime checks

- The compatibility fixture reads and rewrites the same Yjs update in the
  registry and vendored Yrs builds. It also tests inserting text immediately
  after a supplementary Unicode character.
- The Linux desktop started in Xvfb with an isolated D-Bus session. The
  AT-SPI registry reported the application, and its accessible root exposed
  the window through `GetChildren`.
- The Linux calendar, locale and document import suites passed. Document
  import includes PDF, DOCX and EPUB fixtures.
- The Windows suite passed all 623 tests with `--test-threads=1`. Two remote
  save tests timed out on the initial parallel run and passed in isolation.
