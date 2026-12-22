# Initialize the alert count counter (#572)

## Summary
`NextId` was never seeded during `initialize`, leaving `get_alert_count` to
read a missing key as 0 while the first alert also received ID 0. `initialize`
now seeds `NextId` to 0 explicitly and documents that ID 0 is valid rather than
an uninitialized sentinel.

## Changes
- `contracts/alert-registry/src/lib.rs`: `initialize` sets `NextId = 0`;
  `get_alert_count` documents the seeded key and valid ID 0.
- `contracts/alert-registry/src/counter_init_tests.rs` (new): asserts count is
  0 after initialize and the first alert has ID 0, then count increments to 1.

## Acceptance criteria
- [x] Counter key initialized during `initialize`.
- [x] ID 0 documented as valid (non-breaking with existing consumers).

## Validation
`cargo test -p alert-registry` — not run here (Rust target cache/disk limits).

closes #572
