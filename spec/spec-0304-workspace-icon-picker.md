# Spec 304 — Workspace icon picker

The create and rename dialogs currently expose a plain glyph field while
workspace settings expose an emoji and image picker.

Given a create or rename dialog, when the user edits its icon, then the
shared workspace picker offers emojis and image upload. Given a draft upload,
when the operation commits, then its image travels with the resulting
workspace. Canceling discards the draft.

Exercise the picker from the real switcher and use the existing workspace
catalog transaction for the icon change.
