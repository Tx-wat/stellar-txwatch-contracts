// SPDX-License-Identifier: Apache-2.0
#![no_std]
#![warn(clippy::pedantic)]

use soroban_sdk::{contract, contractimpl, symbol_short, vec, Address, Env, String, Symbol, Vec};

mod guards;
mod storage;
mod types;

pub use types::{ContractError, DataKey, WatcherInfo};

/// Number of ledgers to extend instance storage TTL by on each access.
/// At ~5s per ledger this is roughly 30 days.
///
/// This is intentionally about 4.3× the `alert-registry` default
/// (`120_960`, ~7 days). The watcher set changes rarely, so a longer TTL
/// keeps the whole registry from being archived during quiet periods. Alert
/// data is written far more often and is stored per entry, so it uses a
/// shorter TTL. See `docs/ttl.md`.
pub const DEFAULT_TTL: u32 = storage::DEFAULT_TTL;

/// Maximum number of watchers that may be registered at once.
pub const MAX_WATCHERS: u32 = 100;

/// Maximum number of addresses accepted by `batch_register_watchers` and
/// `batch_remove_watchers` in one call (#421).
pub const MAX_BATCH_SIZE: u32 = 20;

/// Percentage of [`MAX_WATCHERS`] at which a `("watcher", "capacity")` event
/// starts being emitted on registration.
pub const CAPACITY_WARN_PERCENT: u32 = 80;

/// Percentage of [`MAX_WATCHERS`] at which a `("watcher", "capacity_critical")`
/// event is emitted on registration, allowing automated escalation (#591).
pub const CAPACITY_CRITICAL_PERCENT: u32 = 90;

/// Maximum byte length of a watcher label.
pub const MAX_LABEL_BYTES: u32 = 64;

/// Maximum page size for paginated watcher reads.
pub const MAX_PAGE_LIMIT: u32 = 50;

// ── Contract ─────────────────────────────────────────────────────────────────

/// On-chain registry for authorized watcher nodes.
///
/// # Admin model
/// The registry supports a **set of admins** (N-of-N independent signers).
/// Any single admin can perform privileged operations (register/remove watchers,
/// add/remove other admins). This eliminates the single-point-of-failure of a
/// sole admin while keeping the authorization model simple and auditable.
///
/// # Watcher records
/// Every registered watcher has a [`WatcherInfo`] record in persistent storage
/// keyed by its address. The record carries the label, registration timestamp,
/// registering admin and the optional expiry. The `Watchers` vec in instance
/// storage remains the enumeration index; authorization checks are O(1) record
/// lookups.
///
/// All admin and watcher mutations emit Soroban events so changes are visible
/// on-chain.
#[contract]
pub struct WatcherRegistry;

#[contractimpl]
impl WatcherRegistry {
    // ── Admin / configuration ───────────────────────────────────────────

    /// Initialize the registry with a single bootstrap admin. Can only be called once.
    ///
    /// A second call returns [`ContractError::AlreadyInitialized`] rather than
    /// silently succeeding. Deploy scripts that run against an existing contract
    /// ID should call [`WatcherRegistry::is_initialized`] first and skip
    /// `initialize` when it returns `true`.
    ///
    /// # Auth
    /// Requires a valid Stellar auth signature from `admin`.
    ///
    /// # Events
    /// Emits `(Symbol("admin"), Symbol("init"))` with data `admin`.
    pub fn initialize(env: Env, admin: Address) -> Result<(), ContractError> {
        admin.require_auth();

        if env.storage().instance().has(&DataKey::Admins) {
            return Err(ContractError::AlreadyInitialized);
        }

        let admins: Vec<Address> = vec![&env, admin.clone()];
        storage::save_admins(&env, &admins);

        env.events()
            .publish((symbol_short!("admin"), symbol_short!("init")), admin);

        Ok(())
    }

    /// Add a new admin to the admin set (any existing admin may call this).
    ///
    /// Idempotent — adding an address that is already an admin is a no-op that
    /// emits no event and changes no state.
    ///
    /// # Auth
    /// Requires a valid Stellar auth signature from `caller`, who must be an
    /// existing admin.
    ///
    /// # Errors
    /// [`ContractError::NotInitialized`] before `initialize`;
    /// [`ContractError::Unauthorized`] when `caller` is not an admin;
    /// Admin management works even while the registry is paused (#571).
    ///
    /// # Events
    /// Emits `(Symbol("admin"), Symbol("add"))` with data `(caller, new_admin)`.
    pub fn add_admin(
        env: Env,
        caller: Address,
        new_admin: Address,
    ) -> Result<(), ContractError> {
        caller.require_auth();
        guards::assert_admin(&env, &caller)?;
        // Admin set mutations intentionally bypass the paused gate (#571) so
        // incidents can be remediated without unpausing first.


        let mut admins = storage::load_admins(&env);
        if admins.contains(&new_admin) {
            return Ok(()); // already an admin, idempotent
        }
        admins.push_back(new_admin.clone());
        storage::save_admins(&env, &admins);

        env.events().publish(
            (symbol_short!("admin"), symbol_short!("add")),
            (caller, new_admin),
        );

        Ok(())
    }

    /// Remove an admin from the admin set (any existing admin may call this).
    ///
    /// Refuses to remove the last admin (`LastAdmin`) so the contract can never
    /// become permanently unmanageable, and refuses with `NotAdmin` when
    /// `target_admin` is not in the admin set (#454).
    ///
    /// An admin may remove themselves (`caller == target_admin`) as long as at
    /// least one other admin remains. A successful self-removal additionally
    /// emits `(Symbol("admin"), Symbol("self_remove"))` with data `caller` for
    /// auditability, since it is usually a mistake.
    ///
    /// # Auth
    /// Requires a valid Stellar auth signature from `caller`, who must be an
    /// existing admin.
    ///
    /// # Events
    /// Emits `(Symbol("admin"), Symbol("remove"))` with data
    /// `(caller, target_admin)`; plus `(Symbol("admin"), Symbol("self_remove"))`
    /// with data `caller` on a self-removal.
    pub fn remove_admin(
        env: Env,
        caller: Address,
        target_admin: Address,
    ) -> Result<(), ContractError> {
        caller.require_auth();
        guards::assert_admin(&env, &caller)?;
        // Admin set mutations intentionally bypass the paused gate (#571) so
        // incidents can be remediated without unpausing first.


        let admins = storage::load_admins(&env);
        if !admins.contains(&target_admin) {
            return Err(ContractError::NotAdmin);
        }
        if admins.len() <= 1 {
            return Err(ContractError::LastAdmin);
        }

        let mut updated: Vec<Address> = vec![&env];
        let mut found = false;
        for i in 0..admins.len() {
            let a = admins.get(i).unwrap();
            if a != target_admin {
                updated.push_back(a);
            } else {
                found = true;
            }
        }
        storage::save_admins(&env, &updated);

        env.events().publish(
            (symbol_short!("admin"), symbol_short!("remove")),
            (caller.clone(), target_admin.clone()),
        );

        if caller == target_admin {
            env.events().publish(
                (symbol_short!("admin"), Symbol::new(&env, "self_remove")),
                caller,
            );
        }

        Ok(())
    }

    /// Transfer the sole admin role to a new address (any existing admin may call this).
    ///
    /// This replaces the **entire** admin set with a single new admin, so it is
    /// only allowed while exactly one admin exists (`MultipleAdminsExist`
    /// otherwise). Use [`add_admin`] + [`remove_admin`] to rotate one member of
    /// a multi-admin set without losing the others.
    ///
    /// # Auth
    /// Requires a valid Stellar auth signature from `admin`, who must be an
    /// existing admin.
    ///
    /// # Events
    /// Emits `(Symbol("admin"), Symbol("transfer"))` with data
    /// `(admin, new_admin)`.
    pub fn transfer_admin(
        env: Env,
        admin: Address,
        new_admin: Address,
    ) -> Result<(), ContractError> {
        admin.require_auth();
        guards::assert_admin(&env, &admin)?;
        guards::assert_not_paused(&env)?;

        if storage::load_admins(&env).len() > 1 {
            return Err(ContractError::MultipleAdminsExist);
        }

        let new_admins: Vec<Address> = vec![&env, new_admin.clone()];
        storage::save_admins(&env, &new_admins);

        env.events().publish(
            (symbol_short!("admin"), symbol_short!("transfer")),
            (admin, new_admin),
        );

        Ok(())
    }

    /// Return `true` if the registry is currently paused.
    #[must_use]
    pub fn is_paused(env: Env) -> bool {
        storage::is_paused(&env)
    }

    /// Set the paused state of the registry (circuit breaker). Any admin may call this.
    ///
    /// Pass `true` to pause and `false` to unpause. Idempotent — setting the
    /// same state again emits no event. While paused all mutating entrypoints
    /// return [`ContractError::ContractPaused`]; read-only queries still work.
    ///
    /// # Auth
    /// Requires a valid Stellar auth signature from `admin`, who must be an
    /// existing admin.
    ///
    /// # Events
    /// Emits `(Symbol("admin"), Symbol("pause"))` with data `true` when pausing,
    /// and `(Symbol("admin"), Symbol("pause"))` with data `false` when unpausing.
    pub fn set_paused(env: Env, admin: Address, paused: bool) -> Result<(), ContractError> {
        admin.require_auth();
        guards::assert_admin(&env, &admin)?;

        if storage::is_paused(&env) == paused {
            return Ok(());
        }

        storage::set_paused(&env, paused);
        env.events().publish(
            (symbol_short!("admin"), symbol_short!("pause")),
            paused,
        );
        Ok(())
    }

    // ── Watcher registration ─────────────────────────────────────────────

    /// Register an authorized watcher node (any admin may call this).
    ///
    /// Idempotent — registering an already-authorized watcher is a no-op that
    /// emits no event. `expires_at` is an optional Unix-seconds timestamp
    /// (`env.ledger().timestamp()` units) after which the watcher is no longer
    /// authorized; pass `None` for a permanent authorization. `label` is an
    /// optional human-readable tag of at most [`MAX_LABEL_BYTES`] bytes.
    ///
    /// # Auth
    /// Requires a valid Stellar auth signature from `admin`, who must be an
    /// existing admin.
    ///
    /// # Errors
    /// [`ContractError::WatcherLimitExceeded`] when the set is full;
    /// [`ContractError::LabelTooLong`] when the label exceeds
    /// [`MAX_LABEL_BYTES`]; plus the shared admin/paused errors.
    ///
    /// # Events
    /// Emits `(Symbol("watcher"), Symbol("register"))` with data
    /// `(watcher: Address)` for each newly registered address, and
    /// `(Symbol("watcher"), Symbol("capacity"))` with data
    /// `(count: u32, MAX_WATCHERS: u32)` once the set reaches
    /// [`CAPACITY_WARN_PERCENT`] of [`MAX_WATCHERS`].
    pub fn register_watcher(
        env: Env,
        admin: Address,
        watcher: Address,
        label: Option<String>,
        expires_at: Option<u64>,
    ) -> Result<(), ContractError> {
        Self::register_watcher_inner(env, admin, watcher, label, expires_at)
    }

    fn register_watcher_inner(
        env: Env,
        admin: Address,
        watcher: Address,
        label: Option<soroban_sdk::String>,
        expires_at: Option<u64>,
    ) -> Result<(), ContractError> {
        admin.require_auth();
        guards::assert_admin(&env, &admin)?;
        guards::assert_not_paused(&env)?;

        let mut watchers = storage::load_watchers(&env);
        if watchers.contains(&watcher) {
            return Ok(()); // already registered, idempotent
        }
        if watchers.len() >= MAX_WATCHERS {
            return Err(ContractError::WatcherLimitExceeded);
        }

        let label = match label {
            None => String::from_str(&env, ""),
            Some(l) => {
                if l.len() > MAX_LABEL_BYTES {
                    return Err(ContractError::LabelTooLong);
                }
                l
            }
        };

        watchers.push_back(watcher.clone());
        storage::save_watchers(&env, &watchers);
        storage::increment_watcher_count(&env);
        storage::save_info(
            &env,
            &WatcherInfo {
                address: watcher.clone(),
                label,
                registered_at: env.ledger().timestamp(),
                registered_by: admin,
                expires_at,
            },
        );

        Self::maybe_emit_capacity(&env);

        env.events().publish(
            (symbol_short!("watcher"), symbol_short!("register")),
            watcher,
        );

        Ok(())
    }

    /// Register up to [`MAX_BATCH_SIZE`] watchers in one call (#421).
    ///
    /// Already-registered and duplicate addresses are skipped without error.
    /// Returns the number of newly registered watchers and emits one
    /// `("watcher", "register")` event per newly added address.
    ///
    /// # Auth
    /// Requires a valid Stellar auth signature from `admin`, who must be an
    /// existing admin.
    ///
    /// # Errors
    /// [`ContractError::BatchTooLarge`] when `watchers.len() > MAX_BATCH_SIZE`;
    /// [`ContractError::WatcherLimitExceeded`] when the total would exceed
    /// [`MAX_WATCHERS`]. The limit check runs before any write, so a rejected
    /// batch leaves the registry untouched.
    pub fn batch_register_watchers(
        env: Env,
        admin: Address,
        watchers: Vec<Address>,
    ) -> Result<u32, ContractError> {
        admin.require_auth();
        guards::assert_admin(&env, &admin)?;
        guards::assert_not_paused(&env)?;

        if watchers.len() > MAX_BATCH_SIZE {
            return Err(ContractError::BatchTooLarge);
        }

        let mut stored = storage::load_watchers(&env);
        let mut added: Vec<Address> = vec![&env];
        for i in 0..watchers.len() {
            let w = watchers.get(i).unwrap();
            if !stored.contains(&w) {
                stored.push_back(w.clone());
                added.push_back(w);
            }
        }
        if stored.len() >= MAX_WATCHERS {
            return Err(ContractError::WatcherLimitExceeded);
        }

        storage::save_watchers(&env, &stored);
        for i in 0..added.len() {
            let w = added.get(i).unwrap();
            storage::increment_watcher_count(&env);
            storage::save_info(
                &env,
                &WatcherInfo {
                    address: w.clone(),
                    label: String::from_str(&env, ""),
                    registered_at: env.ledger().timestamp(),
                    registered_by: admin.clone(),
                    expires_at: None,
                },
            );
            env.events().publish(
                (symbol_short!("watcher"), symbol_short!("register")),
                w,
            );
        }
        if !added.is_empty() {
            Self::maybe_emit_capacity(&env);
        }

        Ok(added.len())
    }

    /// Set or clear the expiry of an already-registered watcher (#622).
    ///
    /// Passing `Some(expiry)` sets a new Unix-seconds expiry (overwriting any
    /// previous one). Passing `None` makes the authorization permanent again by
    /// clearing the `expires_at` field of the watcher record; the registration
    /// timestamp and label are left untouched.
    ///
    /// # Auth
    /// Requires a valid Stellar auth signature from `admin`, who must be an
    /// existing admin.
    ///
    /// # Errors
    /// [`ContractError::WatcherNotFound`] when `watcher` is not registered.
    ///
    /// # Events
    /// Emits `(Symbol("watcher"), Symbol("renew"))` with data
    /// `(watcher: Address, new_expiry: Option<u64>)`.
    pub fn renew_watcher(
        env: Env,
        admin: Address,
        watcher: Address,
        new_expiry: Option<u64>,
    ) -> Result<(), ContractError> {
        admin.require_auth();
        guards::assert_admin(&env, &admin)?;
        guards::assert_not_paused(&env)?;

        if storage::load_info(&env, &watcher).is_none() {
            return Err(ContractError::WatcherNotFound);
        }
        storage::set_expiry(&env, &watcher, new_expiry);

        env.events().publish(
            (symbol_short!("watcher"), symbol_short!("renew")),
            (watcher, new_expiry),
        );
        Ok(())
    }

    /// Remove (deauthorize) a watcher (any admin may call this).
    ///
    /// # Auth
    /// Requires a valid Stellar auth signature from `admin`, who must be an
    /// existing admin.
    ///
    /// # Errors
    /// [`ContractError::WatcherNotFound`] when the watcher address is not
    /// currently registered; no state change or event occurs in that case.
    ///
    /// # Events
    /// Emits `(Symbol("watcher"), Symbol("remove"))` with data
    /// `(watcher: Address)`. Dependent systems (e.g. `AlertRegistry`
    /// watcher-gating) should listen for this event to revoke trust
    /// immediately.
    pub fn remove_watcher(
        env: Env,
        admin: Address,
        watcher: Address,
    ) -> Result<(), ContractError> {
        admin.require_auth();
        guards::assert_admin(&env, &admin)?;
        guards::assert_not_paused(&env)?;

        let watchers = storage::load_watchers(&env);
        let mut updated: Vec<Address> = vec![&env];
        let mut removed = false;
        for i in 0..watchers.len() {
            let w = watchers.get(i).unwrap();
            if w == watcher {
                removed = true;
            } else {
                updated.push_back(w);
            }
        }
        if !removed {
            return Err(ContractError::WatcherNotFound);
        }
        storage::save_watchers(&env, &updated);
        storage::decrement_watcher_count(&env);
        storage::remove_info(&env, &watcher);

        env.events().publish(
            (symbol_short!("watcher"), symbol_short!("remove")),
            watcher,
        );

        Ok(())
    }

    /// Remove several watchers in one call, skipping any that are not registered (#421).
    ///
    /// Returns the number of watchers actually removed. Addresses that are not
    /// in the registry (including duplicates within `watchers`) are skipped
    /// without error. A batch larger than [`MAX_BATCH_SIZE`] is rejected with
    /// [`ContractError::BatchTooLarge`] and nothing is changed; an empty result
    /// also performs no write.
    ///
    /// # Auth
    /// Requires a valid Stellar auth signature from `admin`, who must be an
    /// existing admin.
    ///
    /// # Events
    /// Emits `(Symbol("watcher"), Symbol("remove"))` with data
    /// `(watcher: Address)` for each address that was actually removed.
    pub fn batch_remove_watchers(
        env: Env,
        admin: Address,
        watchers: Vec<Address>,
    ) -> Result<u32, ContractError> {
        admin.require_auth();
        guards::assert_admin(&env, &admin)?;
        guards::assert_not_paused(&env)?;

        if watchers.len() > MAX_BATCH_SIZE {
            return Err(ContractError::BatchTooLarge);
        }

        let mut current = storage::load_watchers(&env);
        let mut removed: Vec<Address> = vec![&env];
        for i in 0..watchers.len() {
            let target = watchers.get(i).unwrap();
            let mut found_at: Option<u32> = None;
            for j in 0..current.len() {
                if current.get(j).unwrap() == target {
                    found_at = Some(j);
                    break;
                }
            }
            if let Some(idx) = found_at {
                current.remove(idx);
                removed.push_back(target);
            }
        }

        let count = removed.len();
        if count == 0 {
            return Ok(0);
        }

        storage::save_watchers(&env, &current);
        for i in 0..count {
            let _ = i;
            storage::decrement_watcher_count(&env);
        }
        for i in 0..count {
            let w = removed.get(i).unwrap();
            storage::remove_info(&env, &w);
            env.events().publish(
                (symbol_short!("watcher"), symbol_short!("remove")),
                w,
            );
        }

        Ok(count)
    }

    /// Atomically replace `old_watcher` with `new_watcher` in a single transaction.
    ///
    /// Useful for key rotation — the old address is deauthorized and the new
    /// address is authorized with no gap between the two operations. If
    /// `new_watcher` is already registered the call still succeeds (the old
    /// entry is removed and the new entry remains) and the watcher count is
    /// unchanged (#379).
    ///
    /// # Auth
    /// Requires a valid Stellar auth signature from `admin`, who must be an
    /// existing admin.
    ///
    /// # Errors
    /// [`ContractError::WatcherNotFound`] when `old_watcher` is not registered.
    ///
    /// # Events
    /// Emits `(Symbol("watcher"), Symbol("remove"))` with data `old_watcher`
    /// and `(Symbol("watcher"), Symbol("replace"))` with data
    /// `(old_watcher, new_watcher)`.
    pub fn replace_watcher(
        env: Env,
        admin: Address,
        old_watcher: Address,
        new_watcher: Address,
    ) -> Result<(), ContractError> {
        admin.require_auth();
        guards::assert_admin(&env, &admin)?;
        guards::assert_not_paused(&env)?;

        let watchers = storage::load_watchers(&env);
        let mut found = false;
        let mut updated: Vec<Address> = vec![&env];
        for i in 0..watchers.len() {
            let w = watchers.get(i).unwrap();
            if w == old_watcher {
                found = true;
            } else {
                updated.push_back(w);
            }
        }
        if !found {
            return Err(ContractError::WatcherNotFound);
        }

        let new_already_present = updated.contains(&new_watcher);
        storage::save_watchers(&env, &updated);
        storage::decrement_watcher_count(&env);
        storage::remove_info(&env, &old_watcher);

        env.events().publish(
            (symbol_short!("watcher"), symbol_short!("remove")),
            old_watcher.clone(),
        );

        if !new_already_present {
            let mut watchers = updated;
            watchers.push_back(new_watcher.clone());
            storage::save_watchers(&env, &watchers);
            storage::increment_watcher_count(&env);
            storage::save_info(
                &env,
                &WatcherInfo {
                    address: new_watcher.clone(),
                    label: String::from_str(&env, ""),
                    registered_at: env.ledger().timestamp(),
                    registered_by: admin,
                    expires_at: None,
                },
            );
        }

        env.events().publish(
            (symbol_short!("watcher"), symbol_short!("replace")),
            (old_watcher, new_watcher),
        );

        Ok(())
    }

    /// Remove all registered watchers in a single admin call.
    ///
    /// This is a bulk deauthorization operation. Each removed watcher emits a
    /// `("watcher", "remove")` event so dependent systems can revoke trust for
    /// every affected address, and each watcher record is deleted, so
    /// `get_watcher_info` / `get_watcher_registered_at` return `None`
    /// afterwards.
    ///
    /// # Auth
    /// Requires a valid Stellar auth signature from `admin`, who must be an
    /// existing admin.
    pub fn clear_all_watchers(env: Env, admin: Address) -> Result<(), ContractError> {
        admin.require_auth();
        guards::assert_admin(&env, &admin)?;
        guards::assert_not_paused(&env)?;

        let watchers = storage::load_watchers(&env);
        for i in 0..watchers.len() {
            let w = watchers.get(i).unwrap();
            storage::remove_info(&env, &w);
            env.events().publish(
                (symbol_short!("watcher"), symbol_short!("remove")),
                w,
            );
        }

        let empty: Vec<Address> = vec![&env];
        storage::save_watchers(&env, &empty);
        storage::set_watcher_count(&env, 0);

        Ok(())
    }

    // ── Read-only queries ────────────────────────────────────────────────

    /// Check if an address is an authorized watcher at the current ledger time.
    ///
    /// Renamed from `is_authorized` for clarity in cross-contract call contexts —
    /// the name makes explicit *what* the address is being authorized as. A
    /// watcher whose expiry has passed is rejected exactly like an unregistered
    /// address. Read-only, no auth, works while paused: `AlertRegistry` calls
    /// this to gate its reads.
    ///
    /// Lazy expiry signalling (#581): the first call to this function after a
    /// watcher's `expires_at` passes emits a `("watcher", "expired")` event
    /// with data `watcher: Address`. Downstream indexers can listen for this
    /// event as a clean on-chain signal that the TTL has lapsed, without
    /// needing a proactive cron job.
    #[must_use]
    pub fn is_watcher_authorized(env: Env, watcher: Address) -> bool {
        let now = env.ledger().timestamp();
        let authorized = storage::is_watcher_authorized_at(&env, &watcher, now);
        // Lazy expiry event: if the watcher is registered but its TTL has
        // passed, emit watcher.expired once so indexers get a clean signal.
        if !authorized {
            if let Some(info) = storage::load_info(&env, &watcher) {
                if let Some(exp) = info.expires_at {
                    if now > exp {
                        env.events().publish(
                            (symbol_short!("watcher"), symbol_short!("expired")),
                            watcher,
                        );
                    }
                }
            }
        }
        authorized
    }

    /// Check whether `watcher` was (or is) authorized at the timestamp `at` (#424).
    ///
    /// Intended for time-locked checks such as dispute resolution, where the
    /// question is "was this watcher authorized at time T?" rather than "is it
    /// authorized now?". The boundary is inclusive: a watcher with expiry `T`
    /// is authorized at `T` and rejected from `T + 1` onwards. Returns `false`
    /// when the watcher is not registered.
    ///
    /// Read-only: no auth is required and it works while paused.
    #[must_use]
    pub fn is_watcher_authorized_at(env: Env, watcher: Address, at: u64) -> bool {
        storage::is_watcher_authorized_at(&env, &watcher, at)
    }

    /// Alias for [`WatcherRegistry::is_watcher_authorized`] kept for backwards
    /// compatibility. The `AlertRegistry` gate may call either name.
    #[must_use]
    pub fn is_authorized(env: Env, watcher: Address) -> bool {
        Self::is_watcher_authorized(env, watcher)
    }

    /// Deprecated alias for [`WatcherRegistry::get_all_watchers`].
    ///
    /// Returns exactly the same result. It is kept for one release so existing
    /// callers can migrate; new code should call `get_all_watchers`.
    #[must_use]
    pub fn get_watchers(env: Env) -> Vec<Address> {
        storage::load_watchers(&env)
    }

    /// Return every registered watcher address, in registration order.
    ///
    /// Read-only, no auth. May be empty.
    #[must_use]
    pub fn get_all_watchers(env: Env) -> Vec<Address> {
        storage::load_watchers(&env)
    }

    /// Return one page of registered watcher addresses (#421).
    ///
    /// `limit` is clamped to [`MAX_PAGE_LIMIT`] and `offset` indexes into the
    /// registration order; an `offset` past the end returns an empty vec.
    /// Read-only, no auth.
    #[must_use]
    pub fn get_all_watchers_paginated(env: Env, offset: u32, limit: u32) -> Vec<Address> {
        let watchers = storage::load_watchers(&env);
        let limit = limit.min(MAX_PAGE_LIMIT);
        let mut page: Vec<Address> = vec![&env];
        let mut i = offset;
        while i < watchers.len() && page.len() < limit {
            page.push_back(watchers.get(i).unwrap());
            i += 1;
        }
        page
    }

    /// Get the full [`WatcherInfo`] record for a registered watcher.
    ///
    /// Returns `None` when the watcher is not registered (including after
    /// removal or expiry-based cleanup of the record). Read-only, no auth.
    #[must_use]
    pub fn get_watcher_info(env: Env, watcher: Address) -> Option<WatcherInfo> {
        storage::extend_info_ttl(&env, &watcher);
        storage::load_info(&env, &watcher)
    }

    /// Return the ledger timestamp at which `watcher` was registered, or `None`
    /// if it is not registered (#426). Read-only, no auth. The value survives
    /// `renew_watcher` calls, which only change the expiry.
    #[must_use]
    pub fn get_watcher_registered_at(env: Env, watcher: Address) -> Option<u64> {
        Self::get_watcher_info(env, watcher).map(|info| info.registered_at)
    }

    /// Return `true` if [`WatcherRegistry::initialize`] has already been called.
    ///
    /// Read-only entrypoint, requires no authorization.
    #[must_use]
    pub fn is_initialized(env: Env) -> bool {
        env.storage().instance().has(&DataKey::Admins)
    }

    /// Check whether a given address is an admin of the registry.
    ///
    /// Returns `false` (not an error) if the contract has not been initialized,
    /// consistent with [`get_admins`], which returns an empty vec in that state.
    /// Read-only entrypoint, requires no authorization.
    #[must_use]
    pub fn is_admin(env: Env, address: Address) -> bool {
        storage::is_admin(&env, &address)
    }

    /// Get all current admin addresses.
    ///
    /// Returns an empty vec (not an error) if the contract has not been
    /// initialized, consistent with [`is_admin`], which returns `false` in that
    /// state. Use [`is_initialized`] to distinguish an uninitialised contract
    /// from one with no admins.
    pub fn get_admins(env: Env) -> Vec<Address> {
        storage::load_admins(&env)
    }

    /// Get the primary admin address (first in the admin set).
    ///
    /// Kept for backwards compatibility. Prefer [`get_admins`] when you need
    /// the full admin set.
    ///
    /// # Errors
    /// [`ContractError::NotInitialized`] before `initialize`.
    pub fn get_admin(env: Env) -> Result<Address, ContractError> {
        if !env.storage().instance().has(&DataKey::Admins) {
            return Err(ContractError::NotInitialized);
        }
        let admins = storage::load_admins(&env);
        // save_admins guarantees at least one entry after initialization
        Ok(admins.get(0).unwrap())
    }

    /// Get the number of registered watchers as a cheap u32 read, avoiding
    /// the cost of fetching and deserializing the full watcher list.
    #[must_use]
    pub fn get_watcher_count(env: Env) -> u32 {
        storage::load_watcher_count(&env)
    }

    /// Count registered watchers whose label starts with `prefix` (#594).
    ///
    /// Organisations use label prefixes (e.g. `prod-`, `staging-`) to group
    /// watcher nodes. This query returns the number of registered watchers that
    /// have a label beginning with `prefix`, enabling label-based capacity
    /// planning without loading and deserialising every [`WatcherInfo`] on the
    /// client.
    ///
    /// Watchers with no label (registered without `register_watcher_with_label`)
    /// are never counted. An empty `prefix` matches every labelled watcher.
    ///
    /// Read-only, no auth required.
    #[must_use]
    pub fn get_watcher_count_by_label_prefix(env: Env, prefix: String) -> u32 {
        let watchers = storage::load_watchers(&env);
        let prefix_len = prefix.len();
        let mut count: u32 = 0;
        for i in 0..watchers.len() {
            let watcher = watchers.get(i).unwrap();
            if let Some(info) = storage::load_info(&env, &watcher) {
                let label = info.label;
                if label.len() >= prefix_len {
                    // Compare byte-by-byte using copy_into_slice on a fixed-size stack buffer.
                    let mut prefix_buf = [0u8; 64];
                    let mut label_buf = [0u8; 64];
                    let p_len = (prefix_len as usize).min(64);
                    let l_len = (label.len() as usize).min(64);
                    prefix.copy_into_slice(&mut prefix_buf[..p_len]);
                    label.copy_into_slice(&mut label_buf[..l_len]);
                    if prefix_buf[..p_len] == label_buf[..p_len] {
                        count += 1;
                    }
                }
            }
        }
        count
    }

    // ── Issue #587: list_expired_watchers ────────────────────────────────────

    /// Return the addresses of all registered watchers whose `expires_at`
    /// timestamp is strictly in the past (#587).
    ///
    /// "Expired" means the watcher has an `expires_at` value that is less than
    /// `env.ledger().timestamp()` at the time of this call.  Watchers with no
    /// expiry set (`expires_at == None`) are never included.
    ///
    /// This lets admins identify watchers that are no longer authorized without
    /// scanning the full registry off-chain, and invoke `remove_watcher` or
    /// `batch_remove_watchers` to clean them up proactively.
    ///
    /// Read-only, no auth required. Works while paused.
    ///
    /// # Returns
    /// A `Vec<Address>` containing the addresses of every expired watcher, in
    /// registration order. Returns an empty vec when no watchers have expired.
    #[must_use]
    pub fn list_expired_watchers(env: Env) -> Vec<Address> {
        let now = env.ledger().timestamp();
        let watchers = storage::load_watchers(&env);
        let mut expired: Vec<Address> = vec![&env];
        for i in 0..watchers.len() {
            let addr = watchers.get(i).unwrap();
            if let Some(info) = storage::load_info(&env, &addr) {
                if let Some(exp) = info.expires_at {
                    if exp < now {
                        expired.push_back(addr);
                    }
                }
            }
        }
        expired
    }

    // ── Internal helpers ─────────────────────────────────────────────────────

    /// Emit capacity warning events when the watcher count crosses the 80% or
    /// 90% thresholds (#591).
    ///
    /// Called after every registration that increases the count. Emits:
    /// - `("watcher", "capacity")` with data `(count, MAX_WATCHERS)` at ≥ 80 %.
    /// - `("watcher", "capacity_critical")` with data `(count, MAX_WATCHERS)`
    ///   at ≥ 90 %, allowing automated escalation distinct from the warning.
    fn maybe_emit_capacity(env: &Env) {
        let count = storage::load_watcher_count(env);
        let warn_threshold = MAX_WATCHERS * CAPACITY_WARN_PERCENT / 100;
        let critical_threshold = MAX_WATCHERS * CAPACITY_CRITICAL_PERCENT / 100;

        if count >= warn_threshold {
            env.events().publish(
                (symbol_short!("watcher"), symbol_short!("capacity")),
                (count, MAX_WATCHERS),
            );
        }
        if count >= critical_threshold {
            env.events().publish(
                (symbol_short!("watcher"), soroban_sdk::Symbol::new(env, "capacity_critical")),
                (count, MAX_WATCHERS),
            );
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod authorization_tests;
#[cfg(test)]
mod batch_remove_tests;
#[cfg(test)]
mod watcher_stress_tests;
#[cfg(test)]
mod watcher_tests;

#[cfg(test)]
mod self_remove_tests;

#[cfg(test)]
mod capacity_warn_tests;

#[cfg(test)]
mod expiry_authorized_at_tests;

#[cfg(test)]
mod watcher_expired_event_tests;

#[cfg(test)]
mod multi_admin_tests;

#[cfg(test)]
mod clear_all_events_tests;

#[cfg(test)]
mod batch_register_tests;

#[cfg(test)]
mod replace_watcher_tests;

#[cfg(test)]
mod batch_remove_unregistered_tests;

#[cfg(test)]
mod register_watcher_idempotent_tests;

#[cfg(test)]
mod renew_all_watchers_tests;

#[cfg(test)]
mod list_expired_watchers_tests;

#[cfg(test)]
mod tests {
    use soroban_sdk::{
        symbol_short,
        testutils::{Address as _, Events as _, Ledger as _},
        vec, Address, Env, FromVal, IntoVal, String, Symbol, Val,
    };

    use crate::{ContractError, WatcherRegistry, WatcherRegistryClient, MAX_PAGE_LIMIT};

    fn setup() -> (Env, Address, WatcherRegistryClient<'static>) {
        let env = Env::default();
        env.mock_all_auths();
        let contract_id = env.register(crate::WatcherRegistry, ());
        let client = WatcherRegistryClient::new(&env, &contract_id);
        let admin = Address::generate(&env);
        client.initialize(&admin);
        (env, admin, client)
    }

    fn register(env: &Env, client: &WatcherRegistryClient, admin: &Address) -> Address {
        let watcher = Address::generate(env);
        client.register_watcher(admin, &watcher, &None, &None);
        watcher
    }

    /// Count `("watcher", "remove")` events emitted so far.
    fn remove_event_count(env: &Env) -> u32 {
        let topic_watcher: Val = symbol_short!("watcher").into_val(env);
        let topic_remove: Val = symbol_short!("remove").into_val(env);
        env.events()
            .all()
            .iter()
            .filter(|(_, topics, _)| {
                topics.len() == 2
                    && topics.get(0).unwrap().shallow_eq(&topic_watcher)
                    && topics.get(1).unwrap().shallow_eq(&topic_remove)
            })
            .count() as u32
    }

    /// Data of the most recent event when it is a `("watcher", "capacity")`
    /// event, else `None`. Only meaningful immediately after the contract call
    /// whose capacity behaviour is under test.
    fn capacity_event_data(env: &Env) -> Option<(u32, u32)> {
        let expected: Vec<Val> =
            (symbol_short!("watcher"), symbol_short!("capacity")).into_val(env);
        let all = env.events().all();
        let last = all.last()?;
        if last.1 == expected {
            Some(<(u32, u32)>::from_val(env, &last.2))
        } else {
            None
        }
    }

    // 1. Happy path — register and check authorization
    #[test]
    fn test_register_and_is_watcher_authorized() {
        let (env, admin, client) = setup();
        let watcher = Address::generate(&env);

        assert!(!client.is_watcher_authorized(&watcher));
        assert_eq!(
            client.try_register_watcher(&admin, &watcher, &None, &None).unwrap(),
            Ok(())
        );
        assert!(client.is_watcher_authorized(&watcher));
    }

    #[test]
    #[should_panic]
    fn test_initialize_requires_admin_auth() {
        let env = Env::default();
        let contract_id = env.register(crate::WatcherRegistry, ());
        let client = WatcherRegistryClient::new(&env, &contract_id);
        let admin = Address::generate(&env);
        client.initialize(&admin);
    }

    // 2. Happy path — remove watcher
    #[test]
    fn test_remove_watcher() {
        let (env, admin, client) = setup();
        let watcher = Address::generate(&env);

        client.register_watcher(&admin, &watcher, &None, &None);
        assert_eq!(
            client.try_remove_watcher(&admin, &watcher).unwrap(),
            Ok(())
        );
        assert!(!client.is_watcher_authorized(&watcher));
    }

    // 3. Happy path — transfer admin (replaces entire admin set)
    #[test]
    fn test_transfer_admin() {
        let (env, admin, client) = setup();
        let new_admin = Address::generate(&env);
        let watcher = Address::generate(&env);

        assert_eq!(
            client.try_transfer_admin(&admin, &new_admin).unwrap(),
            Ok(())
        );
        // new admin can register watchers
        assert_eq!(
            client
                .try_register_watcher(&new_admin, &watcher, &None, &None)
                .unwrap(),
            Ok(())
        );
        assert!(client.is_watcher_authorized(&watcher));
    }

    // 3b. transfer_admin with several admins is refused
    #[test]
    fn test_transfer_admin_requires_single_admin() {
        let (env, admin, client) = setup();
        let second_admin = Address::generate(&env);
        let new_admin = Address::generate(&env);

        client.add_admin(&admin, &second_admin);
        assert_eq!(
            client.try_transfer_admin(&admin, &new_admin).unwrap_err().unwrap(),
            ContractError::MultipleAdminsExist
        );
    }

    // 3c. transfer_admin emits an event
    #[test]
    fn test_transfer_admin_emits_event() {
        let (env, admin, client) = setup();
        let new_admin = Address::generate(&env);

        client.transfer_admin(&admin, &new_admin);

        let (_, topics, _) = env.events().all().last().unwrap();
        assert_eq!(
            topics,
            (symbol_short!("admin"), symbol_short!("transfer")).into_val(&env)
        );
    }

    // 4. Unauthorized register rejected
    #[test]
    fn test_register_unauthorized() {
        let (env, _admin, client) = setup();
        let attacker = Address::generate(&env);
        let watcher = Address::generate(&env);

        assert_eq!(
            client
                .try_register_watcher(&attacker, &watcher, &None, &None)
                .unwrap_err()
                .unwrap(),
            ContractError::Unauthorized
        );
    }

    // 5. Unauthorized remove rejected
    #[test]
    fn test_remove_unauthorized() {
        let (env, admin, client) = setup();
        let attacker = Address::generate(&env);
        let watcher = register(&env, &client, &admin);

        assert_eq!(
            client.try_remove_watcher(&attacker, &watcher).unwrap_err().unwrap(),
            ContractError::Unauthorized
        );
    }

    // 6. Edge case — double initialize returns AlreadyInitialized error
    #[test]
    fn test_double_initialize() {
        let (env, _admin, client) = setup();
        let other = Address::generate(&env);
        let err = client.try_initialize(&other).unwrap_err().unwrap();
        assert_eq!(err, ContractError::AlreadyInitialized);
    }

    // is_initialized reflects first and second initialize
    #[test]
    fn test_is_initialized() {
        let env = Env::default();
        env.mock_all_auths();
        let contract_id = env.register(crate::WatcherRegistry, ());
        let client = WatcherRegistryClient::new(&env, &contract_id);
        assert!(!client.is_initialized());

        let admin = Address::generate(&env);
        client.initialize(&admin);
        assert!(client.is_initialized());

        let other = Address::generate(&env);
        assert_eq!(
            client.try_initialize(&other).unwrap_err().unwrap(),
            ContractError::AlreadyInitialized
        );
        assert!(client.is_initialized());
        assert_eq!(client.get_admins(), vec![&env, admin]);
    }

    // 7. Edge case — get_watchers returns empty before any registration
    #[test]
    fn test_get_watchers_empty() {
        let (_env, _admin, client) = setup();
        assert_eq!(client.get_watchers().len(), 0);
        assert_eq!(client.get_all_watchers().len(), 0);
        assert_eq!(client.get_watcher_count(), 0);
    }

    // 7b. Deprecated alias — get_watchers returns the same list as get_all_watchers
    #[test]
    fn test_get_watchers_matches_get_all_watchers() {
        let (env, admin, client) = setup();
        let w1 = Address::generate(&env);
        let w2 = Address::generate(&env);
        client.register_watcher(&admin, &w1, &None, &None);
        client.register_watcher(&admin, &w2, &None, &None);

        assert_eq!(client.get_watchers(), client.get_all_watchers());
        assert_eq!(client.get_all_watchers_paginated(&0, &MAX_PAGE_LIMIT).len(), 2);
        assert_eq!(client.get_all_watchers_paginated(&1, &MAX_PAGE_LIMIT).len(), 1);
        assert_eq!(client.get_all_watchers_paginated(&5, &MAX_PAGE_LIMIT).len(), 0);
        assert_eq!(client.get_all_watchers_paginated(&0, &u32::MAX).len(), 2);
    }

    // 8. Edge case — register same watcher twice is idempotent
    #[test]
    fn test_register_idempotent() {
        let (env, admin, client) = setup();
        let watcher = Address::generate(&env);

        assert_eq!(
            client.try_register_watcher(&admin, &watcher, &None, &None).unwrap(),
            Ok(())
        );
        assert_eq!(
            client.try_register_watcher(&admin, &watcher, &None, &None).unwrap(),
            Ok(())
        );
        assert_eq!(client.get_watchers().len(), 1);
        assert_eq!(client.get_watcher_count(), 1);
    }

    // 8b. Edge case — repeated calls with the same watcher stay idempotent
    #[test]
    fn test_register_idempotent_after_five_duplicates() {
        let (env, admin, client) = setup();
        let watcher = Address::generate(&env);

        for _ in 0..5 {
            assert_eq!(
                client.try_register_watcher(&admin, &watcher, &None, &None).unwrap(),
                Ok(())
            );
        }
        assert_eq!(client.get_watchers().len(), 1);
    }

    // 9. Multiple watchers
    #[test]
    fn test_multiple_watchers() {
        let (env, admin, client) = setup();
        let w1 = Address::generate(&env);
        let w2 = Address::generate(&env);
        let w3 = Address::generate(&env);

        client.register_watcher(&admin, &w1, &None, &None);
        client.register_watcher(&admin, &w2, &None, &None);
        client.register_watcher(&admin, &w3, &None, &None);

        assert_eq!(client.get_watchers().len(), 3);
        assert!(client.is_watcher_authorized(&w1));
        assert!(client.is_watcher_authorized(&w2));
        assert!(client.is_watcher_authorized(&w3));
    }

    // 9b. Register 3 watchers, remove all 3, verify empty list
    #[test]
    fn test_remove_all_watchers_returns_empty() {
        let (env, admin, client) = setup();
        let w1 = Address::generate(&env);
        let w2 = Address::generate(&env);
        let w3 = Address::generate(&env);

        client.register_watcher(&admin, &w1, &None, &None);
        client.register_watcher(&admin, &w2, &None, &None);
        client.register_watcher(&admin, &w3, &None, &None);
        assert_eq!(client.get_watchers().len(), 3);

        client.remove_watcher(&admin, &w1);
        client.remove_watcher(&admin, &w2);
        client.remove_watcher(&admin, &w3);
        assert_eq!(client.get_watchers().len(), 0);
        assert_eq!(client.get_watcher_count(), 0);
    }

    // 10. get_admin returns correct admin
    #[test]
    fn test_get_admin() {
        let (_env, admin, client) = setup();
        assert_eq!(client.get_admin().unwrap(), admin);
    }

    #[test]
    fn test_get_admin_uninitialized() {
        let env = Env::default();
        env.mock_all_auths();
        let contract_id = env.register(crate::WatcherRegistry, ());
        let client = WatcherRegistryClient::new(&env, &contract_id);

        assert_eq!(
            client.try_get_admin().unwrap_err().unwrap(),
            ContractError::NotInitialized
        );
        // get_admins is consistent with is_admin: empty / false, no error.
        assert_eq!(client.get_admins().len(), 0);
        assert!(!client.is_admin(&Address::generate(&env)));
    }

    // 11. get_admin panics with NotInitialized when contract is not initialized
    #[test]
    #[should_panic]
    fn test_get_admin_not_initialized() {
        let env = Env::default();
        env.mock_all_auths();
        let contract_id = env.register(crate::WatcherRegistry, ());
        let client = WatcherRegistryClient::new(&env, &contract_id);
        client.get_admin();
    }

    // 12. clear_all_watchers removes all watchers and their records
    #[test]
    fn test_clear_all_watchers() {
        let (env, admin, client) = setup();
        let w1 = Address::generate(&env);
        let w2 = Address::generate(&env);
        let w3 = Address::generate(&env);

        client.register_watcher(&admin, &w1, &None, &None);
        client.register_watcher(&admin, &w2, &None, &None);
        client.register_watcher(&admin, &w3, &None, &None);
        assert_eq!(client.get_watchers().len(), 3);

        assert_eq!(client.try_clear_all_watchers(&admin).unwrap(), Ok(()));
        assert_eq!(client.get_watchers().len(), 0);
        assert_eq!(client.get_watcher_count(), 0);
        assert!(!client.is_authorized(&w1));
        assert!(!client.is_authorized(&w2));
        assert!(!client.is_authorized(&w3));
        assert_eq!(client.get_watcher_info(&w1), None);
        assert_eq!(client.get_watcher_registered_at(&w2), None);
        // One remove event per watcher was emitted.
        assert_eq!(remove_event_count(&env), 3);
    }

    // 13. clear_all_watchers rejects non-admin
    #[test]
    fn test_clear_all_watchers_unauthorized() {
        let (env, admin, client) = setup();
        let attacker = Address::generate(&env);

        client.register_watcher(&admin, &Address::generate(&env), &None, &None);

        assert_eq!(
            client.try_clear_all_watchers(&attacker).unwrap_err().unwrap(),
            ContractError::Unauthorized
        );
        assert_eq!(client.get_watchers().len(), 1);
    }

    // 14. clear_all_watchers on empty list is a no-op (does not error)
    #[test]
    fn test_clear_all_watchers_empty() {
        let (_env, admin, client) = setup();

        assert_eq!(client.try_clear_all_watchers(&admin).unwrap(), Ok(()));
        assert_eq!(client.get_watchers().len(), 0);
    }

    // 15. old admin cannot act after transfer
    #[test]
    fn test_old_admin_rejected_after_transfer() {
        let (env, admin, client) = setup();
        let new_admin = Address::generate(&env);
        let watcher = Address::generate(&env);

        assert_eq!(
            client.try_transfer_admin(&admin, &new_admin).unwrap(),
            Ok(())
        );
        assert_eq!(
            client
                .try_register_watcher(&admin, &watcher, &None, &None)
                .unwrap_err()
                .unwrap(),
            ContractError::Unauthorized
        );
    }

    // ── Multi-admin tests ─────────────────────────────────────────────────────

    // 16. add_admin — second admin can perform privileged operations
    #[test]
    fn test_add_admin_grants_privileges() {
        let (env, admin, client) = setup();
        let second_admin = Address::generate(&env);
        let watcher = Address::generate(&env);

        assert_eq!(client.try_add_admin(&admin, &second_admin).unwrap(), Ok(()));

        // second admin can now register watchers
        assert_eq!(
            client
                .try_register_watcher(&second_admin, &watcher, &None, &None)
                .unwrap(),
            Ok(())
        );
        assert!(client.is_authorized(&watcher));
    }

    // 17. add_admin is idempotent
    #[test]
    fn test_add_admin_idempotent() {
        let (env, admin, client) = setup();
        let second_admin = Address::generate(&env);

        client.add_admin(&admin, &second_admin);
        client.add_admin(&admin, &second_admin);

        assert_eq!(client.get_admins().len(), 2);
        assert!(client.is_admin(&admin));
        assert!(client.is_admin(&second_admin));
    }

    // 18. remove_admin — removed admin loses privileges
    #[test]
    fn test_remove_admin_revokes_privileges() {
        let (env, admin, client) = setup();
        let second_admin = Address::generate(&env);
        let watcher = Address::generate(&env);

        client.add_admin(&admin, &second_admin);
        assert_eq!(
            client.try_remove_admin(&admin, &second_admin).unwrap(),
            Ok(())
        );

        assert_eq!(
            client
                .try_register_watcher(&second_admin, &watcher, &None, &None)
                .unwrap_err()
                .unwrap(),
            ContractError::Unauthorized
        );
    }

    // 19. remove_admin — cannot remove the last admin
    #[test]
    fn test_remove_last_admin_rejected() {
        let (_env, admin, client) = setup();

        assert_eq!(
            client.try_remove_admin(&admin, &admin).unwrap_err().unwrap(),
            ContractError::LastAdmin
        );
    }

    // remove_admin — non-admin target is refused with NotAdmin (#454)
    #[test]
    fn test_remove_admin_target_not_admin() {
        let (env, admin, client) = setup();
        let second_admin = Address::generate(&env);
        let stranger = Address::generate(&env);

        client.add_admin(&admin, &second_admin);
        assert_eq!(
            client.try_remove_admin(&admin, &stranger).unwrap_err().unwrap(),
            ContractError::NotAdmin
        );
        assert_eq!(client.get_admins().len(), 2);
    }

    // remove_admin — self-removal succeeds when another admin remains
    #[test]
    fn test_admin_self_remove_with_other_admin() {
        let (env, admin, client) = setup();
        let second_admin = Address::generate(&env);
        client.add_admin(&admin, &second_admin);

        assert_eq!(client.try_remove_admin(&admin, &admin).unwrap(), Ok(()));

        // Check events before any further read-only call resets the event buffer.
        let (_, topics, _) = env.events().all().last().unwrap();
        assert_eq!(
            topics,
            (symbol_short!("admin"), Symbol::new(&env, "self_remove")).into_val(&env)
        );

        assert!(!client.is_admin(&admin));
        assert!(client.is_admin(&second_admin));
    }

    // 20. get_admins returns all admins
    #[test]
    fn test_get_admins() {
        let (env, admin, client) = setup();
        let second_admin = Address::generate(&env);

        client.add_admin(&admin, &second_admin);

        let admins = client.get_admins();
        assert_eq!(admins.len(), 2);
        assert_eq!(admins, vec![&env, admin.clone(), second_admin.clone()]);
    }

    // 21. non-admin cannot add_admin
    #[test]
    fn test_add_admin_unauthorized() {
        let (env, _admin, client) = setup();
        let attacker = Address::generate(&env);
        let victim = Address::generate(&env);

        assert_eq!(
            client.try_add_admin(&attacker, &victim).unwrap_err().unwrap(),
            ContractError::Unauthorized
        );
    }

    // 22. non-admin cannot remove_admin
    #[test]
    fn test_remove_admin_unauthorized() {
        let (env, admin, client) = setup();
        let attacker = Address::generate(&env);

        assert_eq!(
            client.try_remove_admin(&attacker, &admin).unwrap_err().unwrap(),
            ContractError::Unauthorized
        );
    }

    // 23. add_admin / remove_admin / remove_watcher emit events
    #[test]
    fn test_admin_and_watcher_events_are_emitted() {
        let (env, admin, client) = setup();
        let second_admin = Address::generate(&env);
        let watcher = Address::generate(&env);

        client.add_admin(&admin, &second_admin);
        let (_, add_topics, _) = env.events().all().last().unwrap();
        assert_eq!(
            add_topics,
            (symbol_short!("admin"), symbol_short!("add")).into_val(&env)
        );

        client.remove_admin(&admin, &second_admin);
        let (_, remove_topics, _) = env.events().all().last().unwrap();
        assert_eq!(
            remove_topics,
            (symbol_short!("admin"), symbol_short!("remove")).into_val(&env)
        );

        client.register_watcher(&admin, &watcher, &None, &None);
        client.remove_watcher(&admin, &watcher);
        assert!(remove_event_count(&env) >= 1);
    }

    // 24. remove_watcher event has the correct topic and data shape
    #[test]
    fn test_remove_watcher_event_shape() {
        let (env, admin, client) = setup();
        let watcher = Address::generate(&env);

        client.register_watcher(&admin, &watcher, &None, &None);
        client.remove_watcher(&admin, &watcher);

        let (_, topics, data) = env.events().all().last().unwrap();
        assert_eq!(
            topics,
            (symbol_short!("watcher"), symbol_short!("remove")).into_val(&env)
        );
        let emitted_watcher: Address = soroban_sdk::FromVal::from_val(&env, &data);
        assert_eq!(emitted_watcher, watcher);
    }

    // 25. remove_watcher on a non-registered address returns WatcherNotFound, no event
    #[test]
    fn test_remove_watcher_not_registered_no_event() {
        let (env, admin, client) = setup();
        let stranger = Address::generate(&env);

        assert_eq!(
            client.try_remove_watcher(&admin, &stranger),
            Err(Ok(ContractError::WatcherNotFound))
        );
        assert_eq!(remove_event_count(&env), 0);
        assert!(!client.is_authorized(&stranger));
    }

    // 26. watcher records: label, registration timestamp, registrar, expiry
    #[test]
    fn test_watcher_info_roundtrip() {
        let (env, admin, client) = setup();
        let watcher = Address::generate(&env);
        let label = String::from_str(&env, "node-eu-1");

        env.ledger().set_timestamp(1_234);
        client.register_watcher(&admin, &watcher, &Some(label.clone()), &Some(9_999));

        let info = client.get_watcher_info(&watcher).unwrap();
        assert_eq!(info.address, watcher);
        assert_eq!(info.label, label);
        assert_eq!(info.registered_at, 1_234);
        assert_eq!(info.registered_by, admin);
        assert_eq!(info.expires_at, Some(9_999));
        assert_eq!(client.get_watcher_registered_at(&watcher), Some(1_234));
    }

    // 27. labels longer than MAX_LABEL_BYTES are rejected
    #[test]
    fn test_register_watcher_label_too_long() {
        let (env, admin, client) = setup();
        let watcher = Address::generate(&env);
        let long_label = String::from_str(
            &env,
            "0123456789012345678901234567890123456789012345678901234567890123456789",
        );

        assert_eq!(
            client
                .try_register_watcher(&admin, &watcher, &Some(long_label), &None)
                .unwrap_err()
                .unwrap(),
            ContractError::LabelTooLong
        );
        assert!(!client.is_watcher_authorized(&watcher));
        assert_eq!(client.get_watcher_count(), 0);
    }

    // 28. renew_watcher clears the expiry when new_expiry is None (#622)
    #[test]
    fn test_renew_watcher_none_clears_expiry() {
        let (env, admin, client) = setup();
        let watcher = Address::generate(&env);

        env.ledger().set_timestamp(100);
        client.register_watcher(&admin, &watcher, &None, &Some(200));
        assert_eq!(client.get_watcher_info(&watcher).unwrap().expires_at, Some(200));

        client.renew_watcher(&admin, &watcher, &None);

        let info = client.get_watcher_info(&watcher).unwrap();
        assert_eq!(info.expires_at, None);
        assert_eq!(info.registered_at, 100);
        assert!(client.is_watcher_authorized(&watcher));

        // Still authorized well past the old expiry.
        env.ledger().set_timestamp(1_000_000);
        assert!(client.is_watcher_authorized(&watcher));
    }

    // 29. renew_watcher overwrites an existing expiry
    #[test]
    fn test_renew_watcher_extends_expiry() {
        let (env, admin, client) = setup();
        let watcher = Address::generate(&env);

        env.ledger().set_timestamp(100);
        client.register_watcher(&admin, &watcher, &None, &Some(200));
        client.renew_watcher(&admin, &watcher, &Some(5_000));

        assert_eq!(client.get_watcher_info(&watcher).unwrap().expires_at, Some(5_000));
        env.ledger().set_timestamp(4_999);
        assert!(client.is_watcher_authorized(&watcher));
        env.ledger().set_timestamp(5_001);
        assert!(!client.is_watcher_authorized(&watcher));
    }

    // 30. renew_watcher on an unregistered watcher returns WatcherNotFound
    #[test]
    fn test_renew_watcher_not_found() {
        let (env, _admin, client) = setup();
        let stranger = Address::generate(&env);

        assert_eq!(
            client.try_renew_watcher(&stranger, &stranger, &None),
            Err(Ok(ContractError::WatcherNotFound))
        );
    }

    // 30b. expired watchers are rejected by is_watcher_authorized (#563)
    #[test]
    fn test_is_watcher_authorized_rejects_expired() {
        let (env, admin, client) = setup();
        let watcher = Address::generate(&env);

        env.ledger().set_timestamp(100);
        client.register_watcher(&admin, &watcher, &None, &Some(200));

        env.ledger().set_timestamp(200);
        assert!(client.is_watcher_authorized(&watcher));

        env.ledger().set_timestamp(201);
        assert!(!client.is_watcher_authorized(&watcher));
        assert!(!client.is_watcher_authorized_at(&watcher, &201));
    }

    // 31. capacity event threshold behaviour
    #[test]
    fn test_capacity_event_not_emitted_below_threshold() {
        let (env, admin, client) = setup();
        client.register_watcher(&admin, &Address::generate(&env), &None, &None);
        assert!(capacity_event_data(&env).is_none());
    }

    #[test]
    fn test_capacity_event_emitted_at_threshold() {
        let (env, admin, client) = setup();
        let threshold = crate::MAX_WATCHERS * crate::CAPACITY_WARN_PERCENT / 100;
        for _ in 0..threshold - 1 {
            client.register_watcher(&admin, &Address::generate(&env), &None, &None);
        }
        // The call that registers number `threshold - 1` must not emit.
        assert!(capacity_event_data(&env).is_none());

        client.register_watcher(&admin, &Address::generate(&env), &None, &None);
        assert_eq!(capacity_event_data(&env), Some((threshold, crate::MAX_WATCHERS)));
    }

    #[test]
    fn test_capacity_event_not_emitted_on_removal() {
        let (env, admin, client) = setup();
        let threshold = crate::MAX_WATCHERS * crate::CAPACITY_WARN_PERCENT / 100;
        let mut last = Address::generate(&env);
        for _ in 0..threshold {
            last = Address::generate(&env);
            client.register_watcher(&admin, &last, &None, &None);
        }
        assert_eq!(
            capacity_event_data(&env),
            Some((threshold, crate::MAX_WATCHERS))
        );

        client.remove_watcher(&admin, &last);
        assert!(capacity_event_data(&env).is_none());
    }

    #[test]
    fn test_batch_capacity_event_when_batch_crosses_threshold() {
        let (env, admin, client) = setup();
        let threshold = crate::MAX_WATCHERS * crate::CAPACITY_WARN_PERCENT / 100;
        let batch_size = crate::MAX_BATCH_SIZE;
        let batches = threshold / batch_size;
        let make_batch = |env: &Env| {
            let mut batch: soroban_sdk::Vec<Address> = vec![env];
            for _ in 0..batch_size {
                batch.push_back(Address::generate(env));
            }
            batch
        };
        for _ in 0..batches - 1 {
            client.batch_register_watchers(&admin, &make_batch(&env));
        }
        // Count is threshold - batch_size: below the threshold, no event.
        assert!(capacity_event_data(&env).is_none());

        client.batch_register_watchers(&admin, &make_batch(&env));
        // Read the event before any other contract call resets the buffer.
        assert_eq!(
            capacity_event_data(&env),
            Some((threshold, crate::MAX_WATCHERS))
        );
        assert_eq!(client.get_watcher_count(), threshold);
    }

    // 32. get_watcher_count decrements correctly after remove_watcher
    #[test]
    fn test_watcher_count_decrements_on_remove() {
        let (env, admin, client) = setup();
        let w1 = Address::generate(&env);
        let w2 = Address::generate(&env);

        client.register_watcher(&admin, &w1, &None, &None);
        client.register_watcher(&admin, &w2, &None, &None);
        assert_eq!(client.get_watcher_count(), 2);

        client.remove_watcher(&admin, &w1);
        assert_eq!(client.get_watcher_count(), 1);

        client.remove_watcher(&admin, &w2);
        assert_eq!(client.get_watcher_count(), 0);
    }

    // 33. register_watcher_limit_enforced
    #[test]
    fn test_register_watcher_limit_enforced() {
        let (env, admin, client) = setup();
        for _ in 0..crate::MAX_WATCHERS {
            client.register_watcher(&admin, &Address::generate(&env), &None, &None);
        }
        assert_eq!(client.get_watcher_count(), crate::MAX_WATCHERS);
        assert_eq!(
            client
                .try_register_watcher(&admin, &Address::generate(&env), &None, &None),
            Err(Ok(ContractError::WatcherLimitExceeded))
        );
        assert_eq!(
            client.get_watcher_count(),
            crate::MAX_WATCHERS,
            "a rejected registration must not change the count"
        );
    }

    // ── replace_watcher tests ─────────────────────────────────────────────────

    // 34. Happy path — replace_watcher swaps old for new
    #[test]
    fn test_replace_watcher_happy_path() {
        let (env, admin, client) = setup();
        let old = Address::generate(&env);
        let new = Address::generate(&env);

        client.register_watcher(&admin, &old, &None, &None);
        assert_eq!(
            client.try_replace_watcher(&admin, &old, &new).unwrap(),
            Ok(())
        );

        assert!(!client.is_authorized(&old));
        assert!(client.is_authorized(&new));
        assert_eq!(client.get_watcher_count(), 1);
        assert_eq!(client.get_all_watchers().len(), 1);
        assert_eq!(client.get_watcher_registered_at(&old), None);
    }

    // 35. replace_watcher errors with WatcherNotFound when old is not registered
    #[test]
    fn test_replace_watcher_old_not_found() {
        let (env, admin, client) = setup();
        let old = Address::generate(&env);
        let new = Address::generate(&env);

        assert_eq!(
            client.try_replace_watcher(&admin, &old, &new).unwrap_err().unwrap(),
            ContractError::WatcherNotFound
        );
    }

    // 36. replace_watcher rejects non-admin
    #[test]
    fn test_replace_watcher_unauthorized() {
        let (env, admin, client) = setup();
        let old = Address::generate(&env);
        let new = Address::generate(&env);
        let attacker = Address::generate(&env);

        client.register_watcher(&admin, &old, &None, &None);
        assert_eq!(
            client
                .try_replace_watcher(&attacker, &old, &new)
                .unwrap_err()
                .unwrap(),
            ContractError::Unauthorized
        );
    }

    // 37. replace_watcher when new_watcher is already registered — does not under-count
    #[test]
    fn test_replace_watcher_new_already_registered() {
        let (env, admin, client) = setup();
        let old = Address::generate(&env);
        let new = Address::generate(&env);

        client.register_watcher(&admin, &old, &None, &None);
        client.register_watcher(&admin, &new, &None, &None);
        assert_eq!(client.get_watcher_count(), 2);

        assert_eq!(
            client.try_replace_watcher(&admin, &old, &new).unwrap(),
            Ok(())
        );

        assert!(!client.is_authorized(&old));
        assert!(client.is_authorized(&new));
        assert_eq!(client.get_watcher_count(), 2);
        assert_eq!(client.get_all_watchers().len(), 2);
    }

    // 38. replace_watcher emits watcher.remove and watcher.replace events
    #[test]
    fn test_replace_watcher_emits_events() {
        let (env, admin, client) = setup();
        let old = Address::generate(&env);
        let new = Address::generate(&env);

        client.register_watcher(&admin, &old, &None, &None);
        client.replace_watcher(&admin, &old, &new);

        let (_, topics, _) = env.events().all().last().unwrap();
        assert_eq!(
            topics,
            (symbol_short!("watcher"), symbol_short!("replace")).into_val(&env)
        );
        assert!(remove_event_count(&env) >= 1);
    }

    // 39. is_admin returns true for registered admins, false for non-admins,
    //     and false when uninitialized
    #[test]
    fn test_is_admin() {
        let env = Env::default();
        env.mock_all_auths();
        let contract_id = env.register(crate::WatcherRegistry, ());
        let client = WatcherRegistryClient::new(&env, &contract_id);

        let admin1 = Address::generate(&env);
        let admin2 = Address::generate(&env);
        let non_admin = Address::generate(&env);

        // Before initialization, is_admin returns false without error
        assert!(!client.is_admin(&admin1));
        assert!(!client.is_admin(&admin2));
        assert!(!client.is_admin(&non_admin));

        // Initialize with admin1
        client.initialize(&admin1);

        // Add admin2 to verify multi-admin set
        client.add_admin(&admin1, &admin2);

        // Verify each admin returns true
        assert!(client.is_admin(&admin1));
        assert!(client.is_admin(&admin2));

        // Verify non-admin returns false
        assert!(!client.is_admin(&non_admin));
    }

    // 40. Pause blocks mutations but keeps reads alive (#623 read-side check)
    #[test]
    fn test_pause_blocks_mutations_and_keeps_reads() {
        let (env, admin, client) = setup();
        let watcher = Address::generate(&env);

        client.register_watcher(&admin, &watcher, &None, &None);

        client.set_paused(&admin, &true);
        assert!(client.is_paused());

        assert_eq!(
            client
                .try_register_watcher(&admin, &Address::generate(&env), &None, &None),
            Err(Ok(ContractError::ContractPaused))
        );
        assert_eq!(
            client.try_remove_watcher(&admin, &watcher),
            Err(Ok(ContractError::ContractPaused))
        );
        assert_eq!(
            client.try_renew_watcher(&admin, &watcher, &None),
            Err(Ok(ContractError::ContractPaused))
        );

        // Reads keep working while paused.
        assert!(client.is_watcher_authorized(&watcher));
        assert_eq!(client.get_watcher_count(), 1);
        assert_eq!(client.get_all_watchers().len(), 1);
        assert!(client.get_watcher_info(&watcher).is_some());

        client.set_paused(&admin, &false);
        assert!(!client.is_paused());
        assert_eq!(
            client.try_remove_watcher(&admin, &watcher).unwrap(),
            Ok(())
        );
    }

    // 41. set_paused is idempotent and only emits on a real transition (#446)
    #[test]
    fn test_set_paused_idempotent_event() {
        let (env, admin, client) = setup();

        client.set_paused(&admin, &true);
        let (_, first_topics, _) = env.events().all().last().unwrap();
        assert_eq!(
            first_topics,
            (symbol_short!("admin"), symbol_short!("pause")).into_val(&env)
        );

        // Repeating the same value emits nothing new.
        let events_before = env.events().all().len();
        client.set_paused(&admin, &true);
        assert_eq!(env.events().all().len(), events_before);

        client.set_paused(&admin, &false);
        let (_, unpause_topics, _) = env.events().all().last().unwrap();
        assert_eq!(
            unpause_topics,
            (symbol_short!("admin"), symbol_short!("pause")).into_val(&env)
        );
    }

    // 42. batch_register_watchers counts, skips duplicates and enforces the batch cap
    #[test]
    fn test_batch_register_watchers_semantics() {
        let (env, admin, client) = setup();
        let w1 = Address::generate(&env);
        let w2 = Address::generate(&env);

        let batch = vec![&env, w1.clone(), w1.clone(), w2.clone()];
        assert_eq!(client.batch_register_watchers(&admin, &batch), 2);
        assert_eq!(client.get_watcher_count(), 2);
        assert!(client.is_watcher_authorized(&w1));

        // Re-registering the same addresses adds nothing.
        assert_eq!(client.batch_register_watchers(&admin, &batch), 0);

        // Oversized batches are rejected atomically.
        let mut oversized = vec![&env];
        for _ in 0..crate::MAX_BATCH_SIZE + 1 {
            oversized.push_back(Address::generate(&env));
        }
        assert_eq!(
            client.try_batch_register_watchers(&admin, &oversized),
            Err(Ok(ContractError::BatchTooLarge))
        );
        assert_eq!(client.get_watcher_count(), 2);
    }
}

#[cfg(test)]
mod admin_paused_tests;
