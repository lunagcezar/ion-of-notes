# Spec 314 — Desktop notifications

Given an editor save or a document action, when it reports progress,
completion, or failure, show its feedback in a notification outside the
document layout. Transient notifications can be closed and expire
automatically. Save errors retain their retry actions until resolved.
Form errors and recovery choices stay with their controls.

Exercise a failed save in the native frame harness and verify that the
message and accessible retry action appear in the notification region.
