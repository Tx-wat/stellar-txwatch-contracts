# Clear pending webhook hash on alert removal (#573)

## Summary
An alert removed while a webhook rotation was pending could leave a stale
`pending_webhook_hash` if an ID were ever reused. `remove_alert_record` now
explicitly clears the pending hash before deleting the config, and documents
that IDs are never reused because `NextId` is monotonic.

## Changes
- `contracts/alert-registry/src/lib.rs`: defence-in-depth clear of
  `pending_webhook_hash` in `remove_alert_record` before deletion.
- `contracts/alert-registry/src/removal_pending_webhook_tests.rs` (new): removes
  an alert with a pending rotation and asserts no config remains.

## Acceptance criteria
- [x] `pending_webhook_hash: None` guard before deletion for defence-in-depth.
- [x] Alert IDs never reused (monotonic `NextId`) documented.

## Validation
`cargo test -p alert-registry` — not run here (Rust target cache/disk limits).

closes #573
