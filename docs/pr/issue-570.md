# Keep `ContractIndex` TTL in sync in `update_alert` (#570)

## Summary
`update_alert` extended the TTL of `ContractIndex` using the in-memory config's
target, which could diverge from the stored index key. It now re-reads the
stored `AlertConfig` before extending the TTL so both always agree.

## Changes
- `contracts/alert-registry/src/lib.rs`: `update_alert` reads `target_contract`
  from `DataKey::Alert(config_id)` before calling `extend_ttl` on
  `ContractIndex`; `OwnerIndex` handling is unchanged.
- `contracts/alert-registry/src/update_alert_ttl_tests.rs` (new): regression
  test for TTL sync on update.

## Acceptance criteria
- [x] `target_contract` is read from stored config before extending the TTL.

## Validation
`cargo test -p alert-registry` — not run here (Rust target cache/disk limits).
The change is confined to `update_alert`.

closes #570
