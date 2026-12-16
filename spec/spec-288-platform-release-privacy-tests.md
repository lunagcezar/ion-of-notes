# Spec 288 — Exercise platform-specific session privacy in the release gate

## Purpose and evidence

Review finding R4-08 identified that the Unix session-permission test lived in
`tests/remote.rs` but the Linux release-assurance step did not run that suite,
while the Windows step had no direct ACL assertion. The assurance job only
checked that the suite name existed somewhere in the job text.

## Acceptance criteria

- Given the Linux release-assurance runner, then it runs the remote suite
  without desktop features and therefore compiles and executes the Unix
  session-permission test.
- Given the Windows release-assurance runner, then it executes a direct test
  that the remembered-session file grants only the current user with a
  protected DACL and no inherited ACE.
- Given the saved session on Windows, then writing it protects the DACL from
  inheriting permissive entries.
- Given the deployment drift test, then each platform's assurance step is
  checked for the exact test targets it must compile and run.

## Test scenarios

Run `saved_session_is_private_on_windows` in `tests/remote.rs` and the updated
workflow assertions in `tests/deployment.rs`. The Linux command is verified by
the structure of the assurance steps and compiled locally without desktop
features.

## Plan

- [x] Observe the missing Unix remote suite selection and Windows ACL test.
- [x] Add the Windows DACL assertion and protect the DACL when writing.
- [x] Select the remote suite in the Linux assurance step and check steps.
- [x] Run the focused tests and full suite.

The Windows ACL regression first failed with seven inherited ACEs; writing the
session now applies `PROTECTED_DACL_SECURITY_INFORMATION`, and the test sees
one non-inherited allowed ACE. The deployment and no-desktop compile checks
passed, along with the default Cargo suite.
