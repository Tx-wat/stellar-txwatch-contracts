# Watcher Registry — Function Reference

Contract that stores authorized watcher node addresses on-chain. Only registered watchers (trusted instances of `stellar-txwatch-core`) may interact with the alert registry's gated reads.

This reference mirrors [`alert-registry.md`](./alert-registry.md): every entrypoint, error code, event and storage key is documented, together with a cross-contract usage example for the alert-registry gate.

---

## Data Types

### `WatcherInfo`

One record per registered watcher, stored in **persistent** storage keyed by the watcher address.

| Field | Type | Description |
|---|---|---|
| `address` | `Address` | The watcher's address |
| `label` | `String` | Human-readable label; empty string when none was supplied |
| `registered_at` | `u64` | Ledger timestamp (`env.ledger().timestamp()` units, Unix seconds) at which the watcher was registered |
| `registered_by` | `Address` | Admin that performed the registration |
| `expires_at` | `Option<u64>` | Optional expiry in Unix seconds. `None` means the authorization never expires; `renew_watcher(..., None)` clears it back to `None` |

The `Watchers` vec (see [Storage](#storage)) stays the enumeration index; the record is what makes `is_watcher_authorized` an O(1) lookup instead of a scan of the whole watcher list.

---

## Constants

| Constant | Value | Meaning |
|---|---|---|
| `MAX_WATCHERS` | 100 | Hard cap on simultaneously registered watchers |
| `MAX_BATCH_SIZE` | 20 | Max entries accepted by `batch_register_watchers` / `batch_remove_watchers` |
| `MAX_LABEL_BYTES` | 64 | Max byte length of a watcher label |
| `MAX_PAGE_LIMIT` | 50 | Max page size accepted by `get_all_watchers_paginated` (larger `limit` values are clamped) |
| `CAPACITY_WARN_PERCENT` | 80 | Percentage of `MAX_WATCHERS` at which the `watcher.capacity` event starts being emitted |
| `DEFAULT_TTL` | 518 400 | Instance/persistent TTL extension in ledgers (~30 days at 5s per ledger) |

`DEFAULT_TTL` is intentionally ~4.3× the alert-registry default (`120_960`, ~7 days): the watcher set changes rarely, while alert data is written often. See [`ttl.md`](./ttl.md).

---

## Functions

### `initialize`

Initializes the registry with a bootstrap admin. Can only be called once.

**Requires auth:** `admin`

**Parameters**

| Name | Type | Description |
|---|---|---|
| `admin` | `Address` | Initial admin of the registry |

**Returns:** `Result<(), ContractError>`

**Errors:** `AlreadyInitialized` on a second call. Deploy scripts that run against an existing contract ID should check `is_initialized` first and skip `initialize` when it returns `true`.

**Events:** `("admin", "init")` with data `(admin: Address)`.

---

### `add_admin`

Adds an address to the admin set. Any existing admin may call this; the registry supports an N-of-N admin set so no single signer is a point of failure.

Idempotent: adding an address that is already an admin changes nothing and emits no event.

**Requires auth:** `caller` (must be an existing admin)

**Parameters**

| Name | Type | Description |
|---|---|---|
| `caller` | `Address` | Admin performing the change |
| `new_admin` | `Address` | Address to add to the admin set |

**Returns:** `Result<(), ContractError>`

**Errors:** `NotInitialized`, `Unauthorized`, `ContractPaused`.

**Events:** `("admin", "add")` with data `(caller: Address, new_admin: Address)`.

---

### `remove_admin`

Removes an admin from the admin set. Any existing admin may call this.

**Requires auth:** `caller` (must be an existing admin)

**Parameters**

| Name | Type | Description |
|---|---|---|
| `caller` | `Address` | Admin performing the change |
| `target_admin` | `Address` | Admin to remove |

**Returns:** `Result<(), ContractError>`

**Errors:** `NotAdmin` when `target_admin` is not in the admin set (#454); `LastAdmin` when the removal would leave zero admins; `NotInitialized`, `Unauthorized`, `ContractPaused`.

**Events:** `("admin", "remove")` with data `(caller: Address, target_admin: Address)`. A successful **self-removal** additionally emits `("admin", "self_remove")` with data `caller`, since removing your own admin role is usually a mistake.

---

### `transfer_admin`

Transfers the admin role to a new address by **replacing the entire admin set** with the single new admin.

**Requires auth:** `admin` (must be an existing admin)

**Parameters**

| Name | Type | Description |
|---|---|---|
| `admin` | `Address` | Current admin |
| `new_admin` | `Address` | Address to become the sole admin |

**Returns:** `Result<(), ContractError>`

**Errors:** `MultipleAdminsExist` (9) when more than one admin is configured.

**Decision (#236):** `transfer_admin` is only allowed when exactly one admin exists, so no admin is ever dropped silently. With several admins, rotate using `add_admin` + `remove_admin` (each emits an auditable event).

**Events:** `("admin", "transfer")` with data `(admin: Address, new_admin: Address)`.

---

### `register_watcher`

Adds an address to the authorized watcher set. Idempotent — registering an already-registered watcher is a no-op that emits no event.

```text
register_watcher(env, admin: Address, watcher: Address,
                 expires_at: Option<u64>, label: Option<String>)
    -> Result<(), ContractError>
```

**Requires auth:** `admin` (must be an existing admin)

**Parameters**

| Name | Type | Description |
|---|---|---|
| `admin` | `Address` | Admin performing the registration |
| `watcher` | `Address` | Watcher address to authorize |
| `expires_at` | `Option<u64>` | Optional expiry in Unix seconds; `None` means permanent |
| `label` | `Option<String>` | Optional human-readable label (max 64 bytes; defaults to the empty string) |

**Returns:** `Result<(), ContractError>`

**Errors:** `WatcherLimitExceeded` when the set already holds `MAX_WATCHERS` (100) watchers; `LabelTooLong` when the label exceeds `MAX_LABEL_BYTES`; `Unauthorized` if `admin` is not an admin; `ContractPaused` while paused; `NotInitialized` before `initialize`.

A rejected registration (limit or label) changes no state.

**Events:** `("watcher", "register")` with data `(watcher: Address)`. Once the set reaches `CAPACITY_WARN_PERCENT` of `MAX_WATCHERS`, each further registration also emits `("watcher", "capacity")` with data `(count: u32, max: u32)`.

---

### `batch_register_watchers`

Registers up to `MAX_BATCH_SIZE` (20) watchers in one call.

```text
batch_register_watchers(env, admin: Address, watchers: Vec<Address>)
    -> Result<u32, ContractError>
```

Already-registered and duplicate addresses in the batch are skipped without error; each newly registered address gets a `WatcherInfo` record (empty label, no expiry) and emits a `register` event.

**Requires auth:** `admin`

**Errors:** `BatchTooLarge` when `watchers.len() > MAX_BATCH_SIZE`; `WatcherLimitExceeded` when the total would exceed `MAX_WATCHERS`. Both checks run before any write, so a rejected batch leaves the registry untouched.

**Returns:** `u32` — the number of watchers newly registered.

**Events:** one `("watcher", "register")` per newly added address, plus `("watcher", "capacity")` when the batch crosses the capacity threshold.

---

### `remove_watcher`

Removes an address from the authorized watcher set and deletes its `WatcherInfo` record, so `get_watcher_info` and `get_watcher_registered_at` return `None` afterwards.

**Requires auth:** `admin`

**Parameters**

| Name | Type | Description |
|---|---|---|
| `admin` | `Address` | Current admin |
| `watcher` | `Address` | Watcher address to remove |

**Returns:** `Result<(), ContractError>`

**Errors:** `WatcherNotFound` when the watcher address is not currently registered; no state change or event occurs in that case.

**Events:** `("watcher", "remove")` with data `(watcher: Address)`. Dependent systems (e.g. `AlertRegistry` watcher-gating) should listen for this event to revoke trust immediately.

---

### `batch_remove_watchers`

Removes up to `MAX_BATCH_SIZE` watchers in one call (#421).

```text
batch_remove_watchers(env, admin: Address, watchers: Vec<Address>)
    -> Result<u32, ContractError>
```

Addresses that are not in the registry (including duplicates within the batch) are skipped without error. A batch larger than `MAX_BATCH_SIZE` is rejected with `BatchTooLarge` and nothing changes; a batch in which nothing matches also performs no write.

**Requires auth:** `admin`

**Returns:** `u32` — the number of watchers actually removed.

**Events:** `("watcher", "remove")` with data `(watcher: Address)` for each address actually removed.

---

### `replace_watcher`

Atomically swaps one watcher for another in a single transaction, for key rotation: the old address is deauthorized and the new address authorized with no gap.

```text
replace_watcher(env, admin: Address, old_watcher: Address, new_watcher: Address)
    -> Result<(), ContractError>
```

If `new_watcher` is already registered the call still succeeds — the old entry is removed, the new entry remains, and the watcher count is unchanged (#379).

**Requires auth:** `admin`

**Errors:** `WatcherNotFound` when `old_watcher` is not registered.

**Events:** `("watcher", "remove")` with data `old_watcher`, then `("watcher", "replace")` with data `(old_watcher: Address, new_watcher: Address)`.

---

### `renew_watcher`

Sets or clears the expiry of an already-registered watcher (#622).

```text
renew_watcher(env, admin: Address, watcher: Address, new_expiry: Option<u64>)
    -> Result<(), ContractError>
```

- `Some(expiry)` overwrites any previous expiry with a new Unix-seconds timestamp.
- `None` clears the `expires_at` field of the watcher record, making the authorization permanent again. The registration timestamp and label are left untouched, so `get_watcher_registered_at` keeps returning the original registration time.

**Requires auth:** `admin`

**Errors:** `WatcherNotFound` when `watcher` is not registered; `ContractPaused` while paused.

**Events:** `("watcher", "renew")` with data `(watcher: Address, new_expiry: Option<u64>)`.

---

### `clear_all_watchers`

Removes every watcher in a single admin call — a bulk deauthorization (emergency stop). Each watcher's `WatcherInfo` record is deleted and the watcher count resets to zero.

**Requires auth:** `admin`

**Parameters:** `admin: Address`

**Returns:** `Result<(), ContractError>`

**Errors:** `Unauthorized`, `NotInitialized`, `ContractPaused`.

**Events:** one `("watcher", "remove")` per removed watcher.

---

### `set_paused` / `is_paused`

Circuit breaker. `set_paused(admin, paused)` engages or releases the pause; any admin may call it.

While paused, every mutating entrypoint except `set_paused` itself returns `ContractPaused`. **Reads are unaffected**: `is_watcher_authorized`, `is_watcher_authorized_at`, the list/count/info getters and `get_admins` all keep working, so `AlertRegistry` watcher-gating continues to answer queries while the watcher registry is paused (#623). Pausing the watcher registry is therefore not a way to silence gated alert reads.

Idempotent: setting the flag to its current value is a no-op and emits no event, so `admin.pause` / `admin.unpause` always mark a real transition (#446).

**Requires auth:** `admin` (for `set_paused`); none for `is_paused`.

**Parameters:** `admin: Address`, `paused: bool`.

**Events:** `("admin", "pause")` or `("admin", "unpause")` with data `(admin: Address)`, on a real transition only.

---

### `is_watcher_authorized`

Checks whether an address is a currently authorized watcher.

A watcher counts as authorized when it is registered **and** its expiry has not passed. A watcher whose expiry has passed is rejected exactly like an unregistered address, including from `AlertRegistry` gated reads.

Renamed from `is_authorized` for clarity in cross-contract call contexts — the name makes explicit *what* the address is being authorized as. Read-only, no auth, works while paused.

**Parameters**

| Name | Type | Description |
|---|---|---|
| `watcher` | `Address` | Address to check |

**Returns:** `bool`

---

### `is_watcher_authorized_at`

Historical variant of the authorization check (#424): answers "was this watcher authorized at time T?" instead of "is it authorized now?".

```text
is_watcher_authorized_at(env, watcher: Address, at: u64) -> bool
```

The boundary is inclusive: a watcher with expiry `T` is authorized at `T` and rejected from `T + 1` onwards. The check is independent of the current ledger timestamp, so it can be used for time-locked checks such as dispute resolution. Returns `false` for unregistered watchers. Read-only, no auth, works while paused.

---

### `is_authorized`

```text
is_authorized(env, watcher: Address) -> bool
```

Backwards-compatible alias for [`is_watcher_authorized`](#is_watcher_authorized). The `AlertRegistry` gate may call either name.

---

### `get_all_watchers` / `get_watchers` (deprecated)

```text
get_all_watchers(env) -> Vec<Address>
get_watchers(env) -> Vec<Address>   // deprecated alias
```

Return every registered watcher address in registration order. Read-only, no auth; may be empty. `get_watchers` returns exactly the same result and is kept for one release so existing callers can migrate.

---

### `get_all_watchers_paginated`

```text
get_all_watchers_paginated(env, offset: u32, limit: u32) -> Vec<Address>
```

Read-only, no auth. `limit` is clamped to `MAX_PAGE_LIMIT` (50), `offset` indexes into the registration order, and an `offset` past the end returns an empty vec.

---

### `get_watcher_count`

Returns the number of registered watchers as a cheap `u32` read, avoiding the cost of fetching and deserializing the full watcher list.

**Parameters:** none

**Returns:** `u32` — the number of authorized watchers.

---

### `get_watcher_info`

```text
get_watcher_info(env, watcher: Address) -> Option<WatcherInfo>
```

Returns the full [`WatcherInfo`](#watcherinfo) record — label, registration timestamp, registering admin and `expires_at` — or `None` when the watcher is not registered (including after removal). Reading the record also extends its storage TTL. Read-only, no auth.

---

### `get_watcher_registered_at`

```text
get_watcher_registered_at(env, watcher: Address) -> Option<u64>
```

Returns the ledger timestamp at which `watcher` was registered (#426), read from `WatcherInfo.registered_at`. Returns `None` if the watcher is not registered (including after removal). The value survives `renew_watcher` calls, which only change the expiry. Read-only, no auth.

---

### `get_admins` / `get_admin` / `is_admin` / `is_initialized`

Admin introspection, all read-only:

- `get_admins(env) -> Result<Vec<Address>, ContractError>` — the full admin set; `NotInitialized` before `initialize`.
- `get_admin(env) -> Result<Address, ContractError>` — the primary admin (first in the set); kept for backwards compatibility, prefer `get_admins`.
- `is_admin(env, address) -> bool` — `true` for admins; `false` (not an error) when uninitialized or for non-admins.
- `is_initialized(env) -> bool` — `true` once `initialize` has succeeded.

---

## Errors

Every entrypoint returns `Result<_, ContractError>`; codes are stable on-chain values.

| Variant | Code | Description |
|---|---|---|
| `AlreadyInitialized` | 1 | `initialize` was called on an already-initialized registry |
| `Unauthorized` | 2 | The caller is not in the admin set |
| `NotInitialized` | 3 | An admin-scoped entrypoint ran before `initialize` |
| `LastAdmin` | 4 | Removing this admin would leave the registry with no admin |
| `WatcherNotFound` | 5 | The watcher address is not currently registered |
| `ContractPaused` | 6 | A mutating entrypoint ran while the registry is paused |
| `BatchTooLarge` | 7 | A batch exceeds `MAX_BATCH_SIZE` (20) |
| `WatcherLimitExceeded` | 8 | Registration would exceed `MAX_WATCHERS` (100) |
| `MultipleAdminsExist` | 9 | `transfer_admin` ran while more than one admin is configured |
| `LabelTooLong` | 10 | A watcher label exceeds `MAX_LABEL_BYTES` (64) |
| `NotAdmin` | 11 | `remove_admin` targeted an address that is not an admin (#454) |

Read-only entrypoints never return errors; they return empty/default values instead (`false`, empty vec, `None`).

---

## Events

All events are published with a two-symbol topic and a single data payload. Off-chain indexers should subscribe to `watcher.*` to track the authorized set, and to `admin.*` to audit registry management.

| Topics | Data | Emitted by |
|---|---|---|
| `("admin", "init")` | `admin: Address` | `initialize` |
| `("admin", "add")` | `(caller: Address, new_admin: Address)` | `add_admin` |
| `("admin", "remove")` | `(caller: Address, target_admin: Address)` | `remove_admin` |
| `("admin", "self_remove")` | `caller: Address` | `remove_admin` when `caller == target_admin` |
| `("admin", "transfer")` | `(admin: Address, new_admin: Address)` | `transfer_admin` |
| `("admin", "pause")` / `("admin", "unpause")` | `admin: Address` | `set_paused`, on a real transition only (#446) |
| `("watcher", "register")` | `watcher: Address` | `register_watcher`, `batch_register_watchers` (once per newly added address) |
| `("watcher", "remove")` | `watcher: Address` | `remove_watcher`, `batch_remove_watchers` (per removed address), `replace_watcher` (for the old address), `clear_all_watchers` (per watcher) |
| `("watcher", "replace")` | `(old_watcher: Address, new_watcher: Address)` | `replace_watcher` |
| `("watcher", "renew")` | `(watcher: Address, new_expiry: Option<u64>)` | `renew_watcher` |
| `("watcher", "capacity")` | `(count: u32, max: u32)` | `register_watcher` / `batch_register_watchers` once the set reaches 80% of `MAX_WATCHERS` |

Idempotent operations (`add_admin` of an existing admin, `register_watcher` of an existing watcher, `set_paused` with the flag's current value) emit no event, so every `watcher.register` / `watcher.remove` event corresponds to a real authorization change.

---

## Storage

All admin-set, enumeration and counter state lives in **instance storage**; the per-watcher record lives in **persistent storage** keyed by address.

| Key | Kind | Value | Description |
|---|---|---|---|
| `DataKey::Admins` | instance | `Vec<Address>` | Current admin set |
| `DataKey::Watchers` | instance | `Vec<Address>` | Authorized watcher addresses, in registration order (enumeration index) |
| `DataKey::WatcherCount` | instance | `u32` | Running count of registered watchers |
| `DataKey::Paused` | instance | `bool` | Circuit-breaker flag |
| `DataKey::WatcherInfo(Address)` | persistent | `WatcherInfo` | Per-watcher label, registration timestamp, registrar and expiry |

Every mutating entrypoint and the hot read path (`is_watcher_authorized`) extend the instance TTL by `DEFAULT_TTL`; reading a watcher record extends that record's persistent TTL, so an actively queried registry is never archived.

---

## Watcher Gating

Watcher gating is an optional check on the alert registry's read queries. When it is on, a caller must be an authorized watcher in this registry before the alert registry returns data. It is off by default. The alert-registry side is documented in [`alert-registry.md`](./alert-registry.md#set_watcher_registry).

### Enable gating

1. Deploy `WatcherRegistry` and call `initialize(admin)`.
2. Register each trusted watcher node with `register_watcher(admin, watcher, expires_at, label)`.
3. Deploy `AlertRegistry` and call `initialize(admin)` on it.
4. As the alert-registry admin, call `set_watcher_registry(admin, <WATCHER_REGISTRY_ID>)` on the alert registry.
5. Confirm with `get_watcher_registry()` on the alert registry. It should return the watcher-registry address.
6. Test with a registered watcher and an unregistered address. The first call should succeed and the second should fail with `ContractError::NotAWatcher`.

Each gated read makes a cross-contract call to `is_watcher_authorized`, so a watcher whose registration has expired (see [`renew_watcher`](#renew_watcher)) is rejected the same way as an unregistered one.

### Pausing the watcher registry does not silence gated reads

`set_paused` only gates **mutations** of this registry. `is_watcher_authorized` is a read, so it keeps answering while the watcher registry is paused: an authorized watcher can still call `get_alerts_for_contract` and the other gated alert-registry reads. Use `remove_watcher`, `batch_remove_watchers`, `replace_watcher` or `clear_all_watchers` to actually revoke read access; use the pause only to freeze registry changes.

### Gated vs ungated functions (alert registry)

| Function | Gated | Notes |
|---|---|---|
| `get_alerts_for_contract` | Yes | `querier` must be a registered watcher |
| `get_contract_alerts_paginated` | Yes | `querier` must be a registered watcher |
| `get_alerts_by_owner` | Yes | `querier` must be a registered watcher |
| `get_alerts_by_owner_paginated` | Yes | `querier` must be a registered watcher |
| `get_active_alerts_for_contract` | Yes | Active-only variant, gated (#452) |
| `get_active_alerts_paginated` | Yes | Gated (#452) |
| `get_alert_ids_for_contract` | Yes | IDs still reveal existence, so gated (#453) |
| `get_alert_ids_by_owner` | Yes | Gated (#453) |
| `get_alert` | No | Single alert by ID |
| `get_alert_active` | No | Active flag by ID |
| `get_alerts_modified_since` / `get_alerts_updated_since` | No | |
| `get_alert_count` / `get_active_alert_count` | No | Counts only |

### Disabling gating

The alert registry's `set_watcher_registry` doc comment says that passing the zero address disables gating. The current code does not implement this: it stores whatever address it is given and does not special-case the zero address. Calling a gated function after that would make a cross-contract call to an address that is not a watcher registry, and the call would fail.

Until that is fixed, there is no supported way to turn gating off once it is on. Do not rely on the zero-address approach. Each call can only replace the configured address with another one; it cannot clear it.

### Cross-contract usage example

This is exactly how `AlertRegistry` consumes the registry: a minimal generated client plus one boolean check in front of the gated read.

```rust
mod watcher_registry_interface {
    use soroban_sdk::{contractclient, Address, Env};

    #[contractclient(name = "WatcherRegistryClient")]
    pub trait WatcherRegistry {
        fn is_watcher_authorized(env: Env, watcher: Address) -> bool;
    }
}

use watcher_registry_interface::WatcherRegistryClient as ExtWatcherClient;

pub fn gated_read(
    env: Env,
    watcher_registry: Option<Address>,
    querier: Address,
) -> Result<(), ContractError> {
    // No registry configured -> gating is off (open access).
    let Some(registry_id) = watcher_registry else {
        return Ok(());
    };

    // Cross-contract read. Works even while the watcher registry is paused,
    // because is_watcher_authorized is a read-only entrypoint.
    let client = ExtWatcherClient::new(&env, &registry_id);
    if !client.is_watcher_authorized(&querier) {
        return Err(ContractError::NotAWatcher);
    }
    Ok(())
}
```

Points to keep in mind when integrating:

- The gate is a read of this registry, so it costs one cross-contract call per gated query. Prefer `get_watcher_count` / `get_all_watchers_paginated` for bulk enumeration instead of `get_all_watchers` when you only need a page.
- Treat `("watcher", "remove")` events as immediate trust revocation: the very next gated read will already reject the address.
- Authorization includes the expiry: `renew_watcher(admin, watcher, None)` re-enables a watcher whose authorization had lapsed, and `renew_watcher(..., Some(t))` re-arms it.
- Gate errors in the consuming contract, not here: this registry answers `true`/`false`; the caller decides which error (`NotAWatcher` in `AlertRegistry`) to surface.

---

## Re-entrancy and cross-contract safety

This contract is safe to call from other Soroban contracts. Soroban executes contract calls atomically and does not allow classic callback-style re-entrancy into the same contract within the same transaction.

All mutating entrypoints in `WatcherRegistry` require the acting admin's `require_auth()` before updating storage, and no state-changing operation performs external callbacks. The only outbound call path is inbound: `AlertRegistry` calls **into** this registry's `is_watcher_authorized`. This makes the registry resistant to standard cross-contract re-entrancy attacks.
