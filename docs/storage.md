
This document describes every storage key used by both contracts, its value type, storage tier (instance vs persistent), and TTL behavior.

---

## AlertRegistry

Source: `contracts/alert-registry/src/lib.rs`

### Storage Keys

| Key | Tier | Value Type | Description |
|---|---|---|---|
| `DataKey::Alert(id: u64)` | Persistent | `AlertConfig` | A single alert configuration, keyed by its numeric ID |
| `DataKey::AlertActive(id: u64)` | Persistent | `bool` | The alert's `active` flag stored on its own, cheaper key |
| `DataKey::Delegate(id: u64)` | Persistent | `Address` | Optional delegate that may act on the owner's behalf for the alert |
| `DataKey::OwnerIndex(addr: Address)` | Persistent | `Vec<u64>` | List of alert IDs owned by a given address |
| `DataKey::ContractIndex(addr: Address)` | Persistent | `Vec<u64>` | List of alert IDs watching a given contract address |
| `DataKey::NextId` | Instance | `u64` | Monotonic counter used to generate unique alert IDs (advanced with `checked_add(1)`, returning `ContractError::CounterOverflow` on `u64::MAX`); managed through the shared `CounterStore` trait (#661) |
| `DataKey::Admin` | Instance | `Vec<Address>` | Admin set. Legacy single-`Address` values are migrated on read |
| `DataKey::Limit` | Instance | `u32` | Optional per-owner active alert limit |
| `DataKey::Paused` | Instance | `bool` | Circuit-breaker flag |
| `DataKey::WatcherRegistry` | Instance | `Address` | Optional `WatcherRegistry` contract address; when set, read queries are gated to registered watchers |

### AlertConfig Fields

| Field | Type | Description |
|---|---|---|
| `label` | `String` | Human-readable name for the alert (max 128 bytes) |
| `webhook_hash` | `String` | SHA-256 hex digest of the webhook URL |
| `rules` | `Vec<String>` | Rule descriptor strings (e.g. `"rule:transfer"`) |
| `owner` | `Address` | Address that owns and may mutate this alert |
| `target_contract` | `Address` | Contract address being watched |
| `created_at` | `u64` | Ledger timestamp at registration |
| `updated_at` | `u64` | Ledger timestamp of the most recent update |
| `active` | `bool` | Whether the alert is currently active |
| `pending_webhook_hash` | `Option<String>` | Pending webhook hash proposed via `propose_webhook`, not yet confirmed. `None` when no rotation is in progress |
| `tags` | `Option<Vec<String>>` | Optional client-side categorization tags (max 10 tags, each max 32 bytes) |

### TTL Behavior

Persistent keys (`Alert`, `AlertActive`, `Delegate`, `OwnerIndex`, `ContractIndex`) are extended by `DEFAULT_TTL` (**120 960 ledgers**, ≈ 7 days at 5 s/ledger) on every write that touches them; the writes all go through the `write_persistent` helper so the `set` and its `extend_ttl` cannot drift apart (#434).

| Function | Keys Extended |
|---|---|
| `register_alert` / `batch_register_alerts` | `Alert(id)`, `AlertActive(id)`, `OwnerIndex(owner)`, `ContractIndex(target)` |
| `update_alert` / `set_alert_active` | `Alert(id)`, `AlertActive(id)`, plus index TTL extensions |
| `update_webhook` / `propose_webhook` / `confirm_webhook` / `update_label` / `update_tags` | `Alert(id)` |
| `renew_alert_ttl` | `Alert(id)`, `OwnerIndex(owner)`, `ContractIndex(target)` — data unchanged |
| `bump_alert` | requested keys, clamped to `MAX_TTL` |
| `remove_alert` / `remove_alert_by_admin` | entries deleted — no TTL extension |

Read-only functions (`get_alert`, `get_alerts_for_contract`, `get_alerts_by_owner`, paginated variants, `get_alert_count`) do **not** extend any persistent TTL.

The `DataKey::NextId` instance entry is renewed by the shared counter store whenever the counter is advanced (#661), and by `bump_alert`, so a registration-quiet contract does not let the counter expire (#212).

> See [docs/ttl.md](ttl.md) for the reasoning behind the per-contract TTL values.

---

## WatcherRegistry

Source: `contracts/watcher-registry/src/lib.rs`, `src/types.rs`, `src/storage.rs`

### Storage Keys
| Key | Tier | Value Type | Description |
|---|---|---|---|
| `DataKey::Admins` | Instance | `Vec<Address>` | Current admin set |
| `DataKey::Watchers` | Instance | `Vec<Address>` | List of authorized watcher node addresses |
| `DataKey::WatcherCount` | Instance | `u64` | Live count of authorized watchers; managed through the shared `CounterStore` trait (#661) |
| `DataKey::Paused` | Instance | `bool` | Circuit-breaker flag |
| `DataKey::Expiries` | Instance | `Map<Address, u64>` | Optional per-watcher expiry timestamps |
| `DataKey::WatcherInfo(addr: Address)` | Persistent | `WatcherInfo` | Per-watcher metadata: `address`, `label`, `registered_at`, `registered_by` |

### TTL Behavior

WatcherRegistry extends its **instance storage** TTL on every mutating function, on every counter write, and on the hot read path `is_watcher_authorized`. Persistent `WatcherInfo` entries are extended by `DEFAULT_TTL` on write.

The extension uses the `DEFAULT_TTL` constant defined in `contracts/watcher-registry/src/lib.rs` (currently 518 400 ledgers, ~30 days at 5 s/ledger) and is applied via `env.storage().instance().extend_ttl(DEFAULT_TTL, DEFAULT_TTL)`.

| Function | TTL Extended |
|---|---|
| `is_watcher_authorized` / `is_watcher_authorized_at` | instance |
| `register_watcher` / `batch_register_watchers` | instance, `WatcherInfo(addr)` |
| `remove_watcher` / `batch_remove_watchers` / `clear_all_watchers` | instance |
| `add_admin` / `remove_admin` / `transfer_admin` | instance |
| `renew_watcher` / `replace_watcher` / `set_paused` | instance |

---

## Storage Tier Summary

| Contract | Tier | Keys | TTL Managed By |
|---|---|---|---|
| AlertRegistry | Persistent | `Alert`, `AlertActive`, `Delegate`, `OwnerIndex`, `ContractIndex` | Contract (`write_persistent`, `DEFAULT_TTL` = 120 960 ledgers) |
| AlertRegistry | Instance | `NextId`, `Admin`, `Limit`, `Paused`, `WatcherRegistry` | Contract (`extend_ttl`, `DEFAULT_TTL` ledgers) |
| WatcherRegistry | Instance | `Admins`, `Watchers`, `WatcherCount`, `Paused`, `Expiries` | Contract (`extend_ttl`, `DEFAULT_TTL` = 518 400 ledgers) |
| WatcherRegistry | Persistent | `WatcherInfo(addr)` | Contract (`extend_ttl`, `DEFAULT_TTL` ledgers) |

## Source of truth for keys

`AlertRegistry` declares its `DataKey`, error and data types in `contracts/alert-registry/src/lib.rs`
and its input validation in `contracts/alert-registry/src/validation.rs` (#659); those are the only
modules the contract compiles. The watcher registry declares its types in
`contracts/watcher-registry/src/types.rs` and re-exports them from `lib.rs`, and its storage
helpers live in `contracts/watcher-registry/src/storage.rs`. Read this document against those
files. Counter state in both contracts is read and written only through the shared
`CounterStore` trait in `contracts/shared` (#661).
