# ADR-004: Watcher expiry — Unix timestamp vs ledger sequence number

**Status:** Accepted

---

## Context

`WatcherRegistry` supports optional per-watcher expiry: an admin can register a
watcher with an `expires_at` value, and `is_watcher_authorized_at` returns
`false` once that threshold is crossed.

Two natural units exist for expiry on Stellar:

1. **Unix timestamp** (`env.ledger().timestamp()`) — wall-clock seconds since
   the Unix epoch, carried in every ledger header.
2. **Ledger sequence number** (`env.ledger().sequence()`) — a monotonically
   increasing integer incremented on every ledger close.

This ADR records why the implementation uses timestamps.

---

## Decision

Expiry is expressed as a **Unix timestamp** (`u64` seconds). The comparison in
`is_watcher_authorized_at` is:

```rust
// returns true while authorized, false once expired
at <= expires_at
```

where `at` defaults to `env.ledger().timestamp()` for real-time checks.

---

## Why timestamps, not sequence numbers

### Human-readable operational contracts

Watcher authorizations are set by human operators and monitored by off-chain
systems. Saying "this watcher expires on 2026-01-01T00:00:00Z" is immediately
meaningful. Saying "this watcher expires at sequence 70 000 000" is not: an
operator must translate it to a date, introducing a manual step and a likely
calculation error.

### Cross-environment consistency

Testnet, futurenet, and mainnet run at different ledger rates and may differ in
their current sequence numbers. A timestamp stays correct across environments
without recalculation. A sequence-number expiry written for mainnet (say,
"sequence + 518 400") maps to a different wall-clock duration on testnet.

### Interoperability with off-chain tooling

The Stellar Horizon API, event indexers, and monitoring pipelines all expose
ledger timestamps natively. Off-chain systems can compare an `expires_at`
timestamp against `Date.now()` with no additional lookups. Sequence-number
comparisons require a live horizon call to fetch the current sequence.

---

## Precision and drift considerations

Stellar does not guarantee a fixed ledger close interval. The nominal rate is
~5 seconds per ledger, but actual intervals vary between roughly 2 and 10
seconds during normal operation, and validators can close ledgers faster or
slower depending on network conditions.

Implications for timestamp-based expiry:

- **Precision:** Expiry is accurate to within one ledger close (~5 s typical,
  up to ~10 s in a slow period). This is acceptable for watcher authorization,
  where the relevant granularity is hours to days.
- **Drift:** Because `ledger().timestamp()` is the consensus-agreed close time
  embedded in the ledger header by validators, it cannot drift or be
  manipulated by a single node or caller. The timestamp advances monotonically
  as a network-level property.
- **Clock skew:** Off-chain callers comparing `Date.now()` against `expires_at`
  should allow a small buffer (e.g. 10–30 s) for the gap between the last
  confirmed ledger timestamp and the current wall-clock time. The contract
  itself only ever reads `env.ledger().timestamp()`, so there is no skew risk
  within the contract.

A sequence-number approach would eliminate the precision question (every ledger
increments exactly once) but would introduce a conversion burden and
cross-environment inconsistency that outweigh the precision benefit for this
use case.

---

## Impact on `is_watcher_authorized_at`

```rust
pub fn is_watcher_authorized_at(env: Env, watcher: Address, at: u64) -> bool {
    // `at` is a Unix timestamp in seconds
    let watchers = storage::load_watchers(&env);
    for i in 0..watchers.len() {
        if watchers.get(i).unwrap() == watcher {
            // Check expiry if one is set
            if let Some(exp) = storage::get_expiry(&env, &watcher) {
                return at <= exp;
            }
            return true; // no expiry — always authorized
        }
    }
    false // not registered
}
```

`is_watcher_authorized` is the real-time variant: it passes `env.ledger().timestamp()` as `at`.

`is_watcher_authorized_at` enables retrospective authorization checks — for
example, verifying that a watcher was authorized at the timestamp of a
historical ledger being audited. This is only coherent with timestamps: asking
"was this watcher authorized at sequence 70 000 000?" is equivalent to asking
"was it authorized at the timestamp of that ledger", which requires the same
timestamp lookup anyway.

---

## Alternatives considered

| Option | Pros | Cons |
|---|---|---|
| Ledger sequence | Exact integer comparison; no ledger-rate assumptions | Opaque to operators; differs across networks; no retrospective use without horizon lookup |
| Unix timestamp ✅ | Human-readable; network-independent; native in Horizon | ~5 s precision; off-chain callers need a small skew buffer |
| Both (store sequence + timestamp) | Covers both use cases | Doubles storage footprint per watcher; two values to keep consistent |

---

## References

- `contracts/watcher-registry/src/lib.rs` — `is_watcher_authorized_at`, `renew_watcher`
- `docs/ttl.md` — TTL constants and their wall-clock equivalents
- ADR-001 — watcher authorization storage model
