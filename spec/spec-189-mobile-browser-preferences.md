# spec-189 — Mobile browser preferences

The self-hosted browser client is the mobile surface in this release. The
desktop Mobile app row links to it when a server is configured.

- Given a narrow browser viewport, when a page is selected, then the page
  list can close to make room for the editor and can be reopened from the
  editor header.
- Given a preference change for navigation, compact spacing or text direction,
  then it is applied without changing workspace data and remembered on the
  device. Direction choices are automatic, left-to-right and right-to-left.

Check delivery of the controls and responsive styles over the existing
browser HTTP smoke seam. Validate the shipped script and exercise the
preferences at a narrow viewport where browser tooling is available.
