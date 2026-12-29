# Spec 575 — Release v0.1.0 and GHCR image publishing

## Scope and evidence

The release workflow produced Linux server and Windows desktop/server archives
on `v*` tags but published no container image to GitHub Container Registry.
The audit identified installable releases and a pullable GHCR image as a P0
adoption item. GitHub Actions availability is not a release blocker: the
documented local buildx fallback produces the same artifact.

## Acceptance and tests

- Given a `v*` tag, when the release workflow runs, then it builds and pushes a
  multi-architecture (`linux/amd64`, `linux/arm64`) server image to `ghcr.io`
  with OCI provenance and an SBOM after release assurance passes.
- Given the published image, when an operator runs the deployment quick start,
  then `ION_OF_NOTES_IMAGE` selects the prebuilt image without building
  locally.
- Given Actions is unavailable, when an operator follows the deployment guide,
  then local quality and smoke checks plus `docker buildx` can publish the same
  image and release assets.
- Given the production and development Compose files, when an image is
  configured, then both honor `ION_OF_NOTES_IMAGE`.

## Plan

Add a container job to the release workflow, allow package writes for that job
only, make the Compose image reference configurable, and document the GHCR
quick start and local fallback. Add a deployment drift test.
