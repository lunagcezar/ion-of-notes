# Spec 587 — OpenAPI 3.1 contract and conformance

## Scope and evidence

The audit prioritised a versioned OpenAPI specification, SDK generation and an
integration ecosystem. The v2 route policy table already owns method/path,
capability, owner-only and page-scope metadata; the project lacked a published
machine-readable contract and a drift check.

## Acceptance and tests

- Given an authenticated v2 client, when it requests
  `GET /api/v2/openapi.json`, then it receives an OpenAPI 3.1.0 document in the
  standard data envelope with info, servers, bearerAuth security scheme,
  required `Ion-Of-Notes-Version` parameter and the OpenAPI endpoint itself.
- Given the route policy table, then every policy path (normalized with `{id}`
  for prefix routes) and every method is present under `paths`, and the
  endpoint has operationId `getOpenApi`.
- Given the components, then core schemas (`Envelope`, `ApiError`,
  `ListResponse`, `Page`, `Block`, `Database`, `DataSource`, `Property`,
  `View`, `Comment`) are present and the info description mentions the version
  header.
- Given a route policy entry changes without updating the generated contract,
  then the conformance test fails because it iterates the live table.

## Plan

Add `RoutePolicy::openapi_path`, expose `route_policies()`, generate the
document from the policy table in `server/routes/openapi.rs`, serve it through
the authenticated v2 dispatcher, document the endpoint and add integration
conformance tests.
