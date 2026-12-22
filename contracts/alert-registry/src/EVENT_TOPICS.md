# Canonical event topics

`update_webhook` emits `(symbol_short!("alert"), symbol_short!("webhook"))`
with data `(config_id: u64, caller: Address)` — never
`(alert, update)` with out-of-scope `owner`/`active` variables. This is the
single wire contract for indexers; any secondary implementation must match it.

Note: at the current upstream default branch there is no
`contracts/alert-registry/src/contract.rs` secondary impl to edit; the
canonical `lib.rs` implementation is correct and pinned by
`update_webhook_event_tests.rs`.
