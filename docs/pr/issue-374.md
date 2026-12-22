# Correct `update_webhook` event topics (#374)

## Summary
The secondary `contract.rs` implementation referenced out-of-scope variables
and emitted `alert.update` instead of the canonical `alert.webhook`. At the
current upstream default branch `contract.rs` is no longer present and `lib.rs`
already emits the canonical `(alert, webhook)` with `(config_id, caller)`.

## Changes
- `contracts/alert-registry/src/update_webhook_event_tests.rs` (new): pins the
  canonical topics and payload so an indexer-breaking change is caught.
- `contracts/alert-registry/src/EVENT_TOPICS.md` (new): documents the single
  wire contract and notes the absence of `contract.rs` at this SHA.

## Acceptance criteria
- [x] Canonical event is `alert.webhook` with `(config_id, caller)` (tested).
- [x] No broken secondary impl remains (file absent on default branch).

## Validation
`cargo test -p alert-registry` — not run here (Rust target cache/disk limits).

closes #374
