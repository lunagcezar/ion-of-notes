---
name: desktop-mobile-ui
description: Build or review native Rust desktop and mobile interfaces, shared controls, responsive layouts, accessibility and lifecycle behavior. Use for visual and input changes.
---

# Verify the interaction across targets

Trace input → action → application operation → view state. Reuse the existing widget family and tokens before introducing another component. Give renderers narrow data and explicit actions. Keep durable rules outside rendering. Bind transient state to stable IDs so filtering and reordering preserve selection and focus.

- Establish roles for typography, spacing, color, icon size, hit targets and motion. Check contrast, text scaling and reduced motion. Pair icon-only actions with localized accessible names. Avoid conveying state through color alone.
- For a shared control verify default, hover where available, pressed, selected, focused, disabled, busy and error states as relevant. Test keyboard traversal, dismissal, focus restoration and screen-reader semantics.
- Derive layout changes from available space, safe areas and text metrics. Check narrow windows, long translations, high density and virtual keyboard occlusion. Provide touch alternatives to hover, drag-only or right-click actions.
- Capture submitted values and session identity before background work. Prevent duplicate submissions. Handle cancellation, late results and an uncertain remote outcome separately. Preserve unsaved input during pause, rotation or process recreation where the product requires recovery.

Use [the interaction matrix](references/matrix.md) to choose fixtures. Verify input effects with interaction tests and inspect rendered output at the supported targets. Record device, viewport, scale, locale and theme. Distinguish headless checks, emulator interaction and physical device evidence. Report unavailable evidence. For existing references, preserve [clean-room scope](../clean-room-reconstruction/SKILL.md).
