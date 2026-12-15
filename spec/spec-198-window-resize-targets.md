# spec-198 — Resize targets for the custom window frame

The user reports a resize target only a few pixels wide. Reserve eight
logical points on each interior edge and extend diagonal grips along the
corners. Pressing a grip starts the native resize and displays its cursor.
Maximized and fullscreen windows use their normal controls. Test geometry
at edges, corners and in the content interior.
