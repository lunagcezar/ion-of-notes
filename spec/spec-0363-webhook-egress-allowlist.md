# Spec 363 - Webhook egress allowlist hardening

Add an operator-controlled egress allowlist for outbound webhook destinations
so a self-hosted deployment can restrict deliveries to known hosts/domains
without weakening the existing SSRF protections. The allowlist is enforced at
subscription creation and again at delivery/DNS resolution.

## Purpose and scope

- Configuration: explicit operator allowlist of hosts (exact names and
  documented wildcard/subdomain syntax) and/or IP CIDRs, provided via
  environment/file, validated at startup; empty/unset keeps current behavior
  (public HTTPS only).
- Enforcement: allowlisted destinations must also pass the existing private/
  loopback/link-local/mapped-IPv6/CGNAT rejection and DNS-pinning rules; the
  allowlist never grants access to disallowed internal addresses unless a
  documented explicit development override exists.
- Apply to all webhook subscription/test-delivery paths and redirects (no
  redirects or re-validate every hop as today); classify allowlist denials with
  a clear error and metric without logging secrets or full query strings.
- Document interaction with proxies/DNS changes/development loopback and
  configuration reload/restart requirements.
- Out of scope: proxy support, mTLS/private CA egress (already separately
  documented), per-workspace allowlists, arbitrary outbound URLs beyond webhooks.

## Evidence

- `src/webhooks.rs` validates URLs and rejects private/loopback/link-local
  hosts; `src/server/webhook_sender.rs` pins the resolved address for delivery
  and prevents SSRF/rebinding.
- `docs/review-response.md` §2 lists an operator egress allowlist as still
  recommended; `docs/security/security-hardening.md` documents webhook SSRF controls.
- `tests/webhooks.rs` covers SSRF and DNS rebinding; `docs/operations/deployment.md`
  documents webhook proxy/CA setup.

## Acceptance criteria

- Given no allowlist is configured, when any webhook is created/delivered, then
  existing public-HTTPS/SSRF behavior is unchanged.
- Given an allowlist is configured, when a subscription URL host is allowed
  (including documented wildcard/subdomain or CIDR form) and publicly
  routable, then creation and delivery succeed as before.
- Given an allowlist is configured, when a URL host is not allowed, then
  creation is rejected with a validation error and existing subscriptions that
  no longer match fail delivery with a classified error/retry policy; no HTTP
  connection is attempted.
- Given the allowlist contains an internal/private/loopback target, when
  delivery runs, then the existing private-address rejection still applies
  unless the explicit documented development override authorizes loopback; the
  allowlist alone cannot bypass SSRF protections.
- Given a hostname resolves to multiple addresses or rebinds after validation,
  when delivery resolves it, then every used address is checked against both
  the allowlist policy and the private-address guard; disallowed resolution is
  refused.
- Given invalid allowlist configuration (malformed host/CIDR/wildcard), when
  the server starts, then startup fails or reports a clear configuration error;
  secrets and full URLs are not logged.
- Given metrics/errors, then allowlist denials are visible without leaking
  destination credentials/query parameters.

## Test scenarios (written before implementation)

1. `tests/webhooks.rs`: allowlist parse/validation, exact/wildcard/CIDR match,
   non-allowlisted creation rejection, delivery rejection, DNS rebinding and
   private-address overlap, no connection attempt (fake listener).
2. `tests/web.rs`/deployment tests: configuration parsing, invalid startup
   behavior, docs/env examples consistent.
3. Regression: existing SSRF/DNS-pinning tests pass unchanged with empty
   allowlist.
4. Error/metric test: classified error and redaction.

## Design

- Add a small allowlist parser/matcher in the webhook policy module shared by
  URL validation and delivery resolution; keep config immutable after startup
  (restart to change) unless a safe reload mechanism already exists.
- Apply match against normalized hostnames and resolved IPs; treat IPv4-mapped
  IPv6 consistently with the existing normalizer.
- Update `docs/security/security-hardening.md`, `docs/operations/deployment.md`, `.env.example`,
  Compose examples and `docs/api-contract.md` error notes.

## Plan

- [ ] Write failing allowlist/matching/SSRF-regression tests.
- [ ] Implement config parsing, startup validation and policy matching at
  creation and delivery.
- [ ] Add redacted errors/metrics and documentation/env examples.
- [ ] Run webhook/web/security/docs checks.

## Verification

- Allowlist and SSRF tests pass; empty configuration preserves prior behavior;
  malformed config fails clearly; docs and env examples match implementation.
