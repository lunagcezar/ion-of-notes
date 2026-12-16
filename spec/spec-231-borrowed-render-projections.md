# Spec 231 - Borrowed rendering projections

The frame view contains the state shared by its renderers. The icon picker
receives its image assets as a slice. The AI settings panel borrows its
provider catalog and response only when the settings dialog is rendered.

## Acceptance criteria

- Given large image assets, when the editor redraws, then construction of the
  general frame view does not clone the assets.
- Given a loaded AI response or model list, when a preview or editor redraws,
  then the general view does not copy those values.
- Given an open picker or AI panel, then rendering and commands still use the
  current feature data.

## Verification

Guard the borrowed projection at the render boundary and run the desktop
integration suite.

The first integration run failed because the general frame view owned the
image asset catalog.
