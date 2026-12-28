# Spec 589 — TypeScript/Python SDKs and n8n integration

## Scope and evidence

The audit prioritised an integration ecosystem after OpenAPI and scoped API
tokens: typed clients for TypeScript and Python plus an n8n workflow recipe.
No third-party runtime dependencies are required so the SDKs stay usable in
self-hosted and isolated environments.

## Acceptance and tests

- Given the TypeScript/JavaScript SDK, then it is a zero-dependency ES module
  with package metadata and declarations, sends `Ion-Of-Notes-Version` and
  `Authorization: Bearer ...`, decodes the data/error envelope, and exposes
  workspace, page, search, view, database/data-source, OpenAPI and token
  methods.
- Given the Python SDK, then it uses only the standard library
  (`urllib.request`), exposes the same capabilities in snake_case, raises a
  structured error for non-2xx responses and supports pagination.
- Given the n8n example, then the workflow JSON is valid, calls the v2 pages
  endpoint, and the guide explains Header Auth with a scoped `ion_tok_...`
  token and the required version header.
- Given the SDK overview, then it links the API contract/OpenAPI endpoint and
  documents TypeScript, Python and n8n usage.

## Plan

Add `sdk/typescript`, `sdk/python`, `sdk/n8n` and `sdk/README.md`; add SDK drift
tests (`tests/sdk.rs`), verify Python syntax and Node module syntax, link the
SDK documentation from the docs hub/README/API contract, and record the
requirement and changelog.
