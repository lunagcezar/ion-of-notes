# Spec 316 — Local link previews

Given a link to a visible workspace page, when the user hovers it, show a
bounded excerpt under the link using the target page's local content and
styling. Fade the excerpt near the lower edge. Closing the hover dismisses
the preview without navigating.

Given an external HTTP(S) link, display the address as plain text on hover.
The preview performs no network requests and does not process external page
markup or images.

Verify the local excerpt and the URL-only result in the native frame harness.
