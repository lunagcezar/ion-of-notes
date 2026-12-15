# Spec 209 — Workspace image icon

Given a workspace with its default icon, clicking the icon opens emoji and image choices. Given a supported local image, the app validates it and uses the resulting asset in General and the page header. Given an invalid image, the current icon is preserved and General shows an error.

Test scenarios: settings search exposes the image option, and existing image asset tests verify validation, texture reuse and rendering. The asset uses the existing workspace persistence path.
