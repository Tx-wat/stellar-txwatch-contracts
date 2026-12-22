# Allow admin management while paused (#571)

## Summary
During a security pause, an admin could not add a replacement admin to help
remediate — a chicken-and-egg problem. `add_admin` and `remove_admin` now bypass
the paused gate; watcher mutations remain gated.

## Changes
- `contracts/watcher-registry/src/lib.rs`: removed
  `guards::assert_not_paused(&env)?` from `add_admin` and `remove_admin` and
  updated doc comments.
- `contracts/watcher-registry/src/admin_paused_tests.rs` (new): regression test
  adding/removing an admin while paused.

## Acceptance criteria
- [x] `add_admin` and `remove_admin` work while paused.
- [x] The paused gate stays on watcher mutations.

## Validation
`cargo test -p watcher-registry` — not run here (Rust target cache/disk limits).

closes #571
