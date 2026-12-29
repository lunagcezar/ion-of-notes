# Spec 633 — Separate enrollment and verification handlers from workspace routing

## Scope and evidence

Review R18-07, R18-16 identified a gap in the shipped flow. Separate enrollment and verification handlers from workspace routing.

## Acceptance and regression scenarios

Given the shared workspace adapter, when checking module boundaries, then device mutation DTOs live in a dedicated handler and client verification helpers remain accessible through the existing facade.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test architecture --test e2ee_identity. The batch gate is cargo test --locked --all-targets.

Red: Shared handler owned enrollment and confirmation DTOs.
Green: targeted gate passed. Architecture and public protocol tests passed. No wire changes.
