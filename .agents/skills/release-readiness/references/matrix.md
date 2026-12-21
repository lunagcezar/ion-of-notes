# Release evidence matrix

One row per artifact and target. Use passed, failed, pending or inapplicable with a reason. Record the environment, build identity, command and evidence for each claim.

| Level | Evidence to retain |
| --- | --- |
| Build | Target triple, features, toolchain, package version, artifact digest and signing verification where applicable |
| Integration | Test results, skipped tests and fixture versions |
| Runtime | Actual installed build, OS or emulator, first interaction, persistence after restart, accessibility and input coverage |
| Operational | Upgrade, interruption, clean restore and rollback evidence for every required persistent component |

Example: a packaged Android build that launches on an emulator has emulator launch evidence only. A physical device, IME composition and migration can remain pending independently. A release decision must identify which gaps block distribution under the target project's criteria.
