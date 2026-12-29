# Spec 590 — Gallery, Timeline and Chart views

## Scope and evidence

The P2 follow-up listed Timeline, Gallery and Chart among represented but not
fully supported layouts. Typed data sources now have relation, decimal,
formula and rollup values, so these three layouts can be meaningful without
inventing new storage: gallery cards, date-grouped timeline and grouped chart
bars over typed rows.

## Acceptance and tests

- Given a data source, when `add_database_view` creates a Gallery view, then
  the configuration persists an optional cover property and rows query in
  data-source order.
- Given a data source with a date property, when a Timeline view is created,
  then rows group by that date property like the calendar.
- Given a data source with an x property and a numeric y property, when a Chart
  view is created, then the configuration records both properties and the
  default `bar` chart type, and rows group by the x property.
- Given Form, Map or Dashboard, then creation still returns unsupported rather
  than presenting a misleading layout.
- Given the desktop database view controls, then Gallery, Timeline and Chart
  are offered when their schema prerequisites exist, and render cards,
  date-grouped timeline and count bars respectively.

## Plan

Extend `ViewConfig` with Gallery/Timeline/Chart variants, create and group them
in the shared workspace model, add desktop renderers and schema-aware view
buttons, update the view integration tests, and document the requirement.
