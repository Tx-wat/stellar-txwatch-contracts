# Event Reference

This document specifies the planned on-chain events emitted by both contracts.
Events follow the Soroban two-topic convention: `(category, action)`.

> **Status:** `register_alert` and `remove_alert` already emit events.
> All other entries below are **planned** — they define the topic and data
> shapes that implementors MUST follow when wiring up the remaining events.

---

## AlertRegistry

### `alert.register`

Emitted when a new alert is successfully registered.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("alert")` |
| Topic 1 | `Symbol("register")` |
| Data | `(id: u64, owner: Address, target_contract: Address)` |

**Status:** ✅ implemented (`register_alert`)

---

### `alert.update`

Emitted when an alert's rules or active flag are changed.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("alert")` |
| Topic 1 | `Symbol("update")` |
| Data | `(id: u64, owner: Address, active: bool)` |

**Status:** ✅ implemented (`update_alert`)

---

### `alert.webhook`

Emitted when an alert's webhook hash is rotated.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("alert")` |
| Topic 1 | `Symbol("webhook")` |
| Data | `(id: u64, caller: Address)` |

> The new hash is intentionally omitted from the event data — it is already
> stored on-chain and can be read via `get_alert`.  Omitting it keeps the
> event payload small and avoids redundancy.

**Status:** ✅ implemented (`update_webhook`)

---

### `alert.wh_prop`

Emitted when the owner proposes a webhook rotation (step 1 of 2) via `propose_webhook`.
The proposed hash is stored as `pending_webhook_hash` and is **not** yet active.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("alert")` |
| Topic 1 | `Symbol("wh_prop")` |
| Data | `(id: u64, caller: Address)` |

> Indexers should treat this event as "rotation pending". The active webhook
> does not change until the matching `alert.webhook` event is seen.

**Status:** ✅ implemented (`propose_webhook`)

---

### `alert.wh_conf` (retired)

An earlier design emitted `alert.wh_conf` from `confirm_webhook`. Issue #204 replaced it with the
canonical `alert.webhook` event, so the current contract **does not emit** `alert.wh_conf`.
Indexers should subscribe to `alert.webhook` for confirmations. Historical ledgers may still
contain `alert.wh_conf` events, and they share the same data shape `(id: u64, caller: Address)`.

**Status:** ⛔ retired (replaced by `alert.webhook` from `confirm_webhook`)

---

### `alert.remove`

Emitted when an alert is removed by its owner or by an admin.

**Owner-initiated removal** (`remove_alert`):

| Field | Value |
|---|---|
| Topic 0 | `Symbol("alert")` |
| Topic 1 | `Symbol("remove")` |
| Data | `(id: u64, caller: Address)` |

**Admin-initiated removal** (`remove_alert_by_admin`):

| Field | Value |
|---|---|
| Topic 0 | `Symbol("alert")` |
| Topic 1 | `Symbol("remove")` |
| Data | `(id: u64, admin: Address, owner: Address)` |

> The event data for admin removals includes both the admin who performed the
> removal **and** the original alert owner.  This allows off-chain indexers
> and audit/compliance systems to correctly attribute the removal without
> having to look up the alert record after deletion.  The two shapes are
> distinguished by tuple arity: owner-initiated events carry 2 fields,
> admin-initiated events carry 3.  See issue #213 for the design rationale.

**Status:** ✅ implemented (`remove_alert`, `remove_alert_by_admin`)

---

### `alert.bump`

Emitted when an alert's TTL is extended via `bump_alert`.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("alert")` |
| Topic 1 | `Symbol("bump")` |
| Data | `(id: u64, ttl: u32)` |

> `ttl` is the **effective** TTL after clamping to `MAX_TTL` (535 680 ledgers
> ≈ 31 days).  Off-chain indexers can use this event to track renewal activity
> and predict when alerts will next expire.

**Status:** ✅ implemented (`bump_alert`)

---

### `alert.tags`

Emitted when an alert's tags are replaced via `update_tags`.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("alert")` |
| Topic 1 | `Symbol("tags")` |
| Data | `(id: u64, caller: Address)` |

> The new tag set is not included in the event. Read it with `get_alert`.

**Status:** ✅ implemented (`update_tags`)

---

### `alert.transfer`

Emitted when an alert changes owner via `transfer_alert_ownership`.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("alert")` |
| Topic 1 | `Symbol("transfer")` |
| Data | `(id: u64, old_owner: Address, new_owner: Address)` |

> Owner indexes are updated in the same transaction. Indexers should move the
> alert from `old_owner` to `new_owner` on this event. A no-op transfer
> (`new_owner == owner`) emits nothing.

**Status:** ✅ implemented (`transfer_alert_ownership`)

---

### `admin.init`

Emitted when the admin role is first initialised.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("admin")` |
| Topic 1 | `Symbol("init")` |
| Data | `(admin: Address)` |

**Status:** ✅ implemented (`initialize`)

---

### `admin.transfer`

Emitted when the admin role is transferred to a new address.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("admin")` |
| Topic 1 | `Symbol("transfer")` |
| Data | `(old_admin: Address, new_admin: Address)` |

**Status:** ✅ implemented (`transfer_admin`)

---

### `admin.limit`

Emitted when the per-owner alert limit is changed.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("admin")` |
| Topic 1 | `Symbol("limit")` |
| Data | `(admin: Address, limit: u32)` |

**Status:** ✅ implemented (`set_per_owner_alert_limit`)

### `admin.watcher_reg`

Emitted when the admin changes the watcher registry address used for read gating
(audit trail, #423). Emitted on every successful call.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("admin")` |
| Topic 1 | `Symbol("watcher_reg")` |
| Data | `(admin: Address, watcher_registry: Address)` |

**Status:** ✅ implemented (`set_watcher_registry`)

---

## WatcherRegistry

The full entrypoint/error/event reference lives in
[`watcher-registry.md`](./watcher-registry.md#events); this section keeps the
per-event indexing details.

### `watcher.register`

Emitted when a new watcher address is authorised.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("watcher")` |
| Topic 1 | `Symbol("register")` |
| Data | `(watcher: Address)` |

**Status:** ✅ implemented (`register_watcher`, `batch_register_watchers`)

---

### `watcher.remove`

Emitted when a watcher address is de-authorised.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("watcher")` |
| Topic 1 | `Symbol("remove")` |
| Data | `(watcher: Address)` |

**Status:** ✅ implemented (`remove_watcher`, `batch_remove_watchers`, `replace_watcher`, `clear_all_watchers`)

> Dependent systems (e.g. `AlertRegistry` watcher-gating, off-chain trust
> stores) **must** subscribe to this event to revoke trust immediately when a
> watcher is deauthorized.  The event is only emitted when the watcher was
> actually present in the registry — removing an unregistered address is a
> silent no-op.

---

### `watcher.replace`

Emitted when a watcher address is rotated for a new one in a single transaction.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("watcher")` |
| Topic 1 | `Symbol("replace")` |
| Data | `(old_watcher: Address, new_watcher: Address)` |

**Status:** ✅ implemented (`replace_watcher`)

---

### `watcher.renew`

Emitted when a watcher's expiry is set or cleared.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("watcher")` |
| Topic 1 | `Symbol("renew")` |
| Data | `(watcher: Address, new_expiry: Option<u64>)` |

**Status:** ✅ implemented (`renew_watcher`)

---

### `watcher.capacity`

Emitted on registration once the watcher set reaches 80% of `MAX_WATCHERS`.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("watcher")` |
| Topic 1 | `Symbol("capacity")` |
| Data | `(count: u32, max: u32)` |

**Status:** ✅ implemented (`register_watcher`, `batch_register_watchers`)

---

### `admin.init`

Emitted when the watcher registry admin is first initialised.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("admin")` |
| Topic 1 | `Symbol("init")` |
| Data | `(admin: Address)` |

**Status:** ✅ implemented (`initialize`)

---

### `admin.add` / `admin.remove`

Emitted when the multi-admin set changes.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("admin")` |
| Topic 1 | `Symbol("add")` / `Symbol("remove")` |
| Data | `(caller: Address, target: Address)` |

**Status:** ✅ implemented (`add_admin`, `remove_admin`). A successful self-removal
additionally emits `("admin", "self_remove")` with data `(caller: Address)`.

---

### `admin.transfer`

Emitted when the watcher registry admin role is transferred.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("admin")` |
| Topic 1 | `Symbol("transfer")` |
| Data | `(old_admin: Address, new_admin: Address)` |

**Status:** ✅ implemented (`transfer_admin`)

---

### `admin.pause` / `admin.unpause`

Emitted when the circuit breaker toggles. Idempotent repeats emit nothing (#446).

| Field | Value |
|---|---|
| Topic 0 | `Symbol("admin")` |
| Topic 1 | `Symbol("pause")` / `Symbol("unpause")` |
| Data | `(admin: Address)` |

**Status:** ✅ implemented (`set_paused`)

---

### `admin.watcher_reg`

Planned event for registering the `AlertRegistry` watcher-registry link (`set_watcher_registry`).
Tracked by issue #423. The data shape below is the proposed shape; implementors must confirm it
against #423 before wiring the event.

| Field | Value |
|---|---|
| Topic 0 | `Symbol("admin")` |
| Topic 1 | `Symbol("watcher_reg")` |
| Data | `(admin: Address, watcher_registry: Address)` |

**Status:** 🔲 planned (`set_watcher_registry`, #423)

---

## Implementation Notes

- All topics use `symbol_short!` macros, which accept strings up to 9 characters.
- Data tuples are XDR-encoded by the Soroban host; keep them small (≤ 3 fields).
- Off-chain indexers should filter by `(topic0, topic1)` pairs, not by contract
  address alone, to support multi-contract deployments.
- When implementing a planned event, add a test that calls
  `env.events().all()` and asserts the emitted topic/data shape matches this
  spec exactly.
