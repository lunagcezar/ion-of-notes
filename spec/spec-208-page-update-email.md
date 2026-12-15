# Spec 208 — Page update email

Given a signed-in member with Resend configured, they can opt in to a weekly page-update summary independent of the workspace digest. They can follow and unfollow a page they can read. The digest selects readable pages they created or follow and excludes the member's own edits.
Given a workspace owner disabling page updates, pending delivery is suppressed while the member's preference is preserved.

Test scenarios: verify that page digests exclude unrelated pages, changes by the recipient, and pages whose access was revoked. Verify existing workspace digest schedules continue independently. The existing Resend smoke test exercises queue and provider status handling.
