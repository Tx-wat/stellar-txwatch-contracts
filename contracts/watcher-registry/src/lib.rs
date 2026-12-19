//! On-chain registry for authorized watcher nodes.
//!
//! Admin mutations emit Soroban events so changes are visible on-chain, and
//! the live watcher counter is managed through the shared [`CounterStore`]
//! trait (#661) so it cannot drift from the alert registry's counter code.

#![no_std]
#![warn(clippy::pedantic)]
use soroban_sdk::{contract, contractimpl, symbol_short, vec, Address, Env, String, Symbol, Vec};

mod guards;
mod storage;
mod types;

pub use types::{ContractError, DataKey, WatcherInfo};

use txwatch_shared::CounterStore;

/// Number of ledgers to extend instance storage TTL by on each access.
/// At ~5s per ledger this is roughly 30 days.
///
/// This is intentionally about 4.3× the `alert-registry` default
/// (`120_960`, ~7 days). The watcher set changes rarely, so a longer TTL
/// keeps the whole registry from being archived during quiet periods. Alert
/// data is written far more often and is stored per entry, so it uses a
/// shorter TTL. See `docs/ttl.md`.
pub const DEFAULT_TTL: u32 = 518_400;

/// Maximum number of watchers that may be registered at once.
pub const MAX_WATCHERS: u32 = 100;

/// Maximum number of addresses accepted by `batch_remove_watchers` and
/// `batch_register_watchers` in one call (#421).
pub const MAX_BATCH_SIZE: u32 = 20;

/// Percentage of [`MAX_WATCHERS`] at which a `("watcher", "capacity")` event
/// starts being emitted on registration.
pub const CAPACITY_WARN_PERCENT: u32 = 80;

/// Maximum byte length of a watcher label.
pub const MAX_LABEL_BYTES: u32 = 64;

/// Maximum page size accepted by `get_all_watchers_paginated`.
pub const MAX_PAGE_LIMIT: u32 = 100;

// ── Contract ─────────────────────────────────────────────────────────────────

/// On-chain registry for authorized watcher nodes.
///
/// # Admin model
/// The registry supports a **set of admins** (N-of-N independent signers).
/// Any single admin can perform privileged operations (register/remove watchers,
/// add/remove other admins). This eliminates the single-point-of-failure of a
/// sole admin while keeping the authorization model simple and auditable.
///
/// All admin mutations emit Soroban events so changes are visible on-chain.
#[contract]
pub struct WatcherRegistry;

// ── Shared counter management (#661) ──────────────────────────────────────────

/// Back the live watcher counter with the shared [`CounterStore`]
/// implementation, the same one `alert-registry` uses for its monotonic ID
/// counter (#661). Unlike the alert counter, this one is a live count: it is
/// incremented on registration, decremented on removal and reset by
/// `clear_all_watchers`.
impl CounterStore for WatcherRegistry {
    type Key = DataKey;
    type Error = ContractError;

    fn counter_key() -> DataKey {
        DataKey::WatcherCount
    }

    /// Read the count and advance it by one, returning the previous value.
    fn increment_count(env: &Env) -> Result<u64, ContractError> {
        let count = Self::load_count(env);
        let next = count
            .checked_add(1)
            .ok_or(ContractError::CounterOverflow)?;
        env.storage().instance().set(&Self::counter_key(), &next);
        Self::after_count_write(env);
        Ok(count)
    }

    /// Live counter: removals step it back towards zero.
    fn decrement_count(env: &Env) {
        let count = Self::load_count(env).saturating_sub(1);
        env.storage().instance().set(&Self::counter_key(), &count);
        Self::after_count_write(env);
    }

    /// Live counter: `clear_all_watchers` sets it back to zero.
    fn reset_count(env: &Env) {
        env.storage().instance().set(&Self::counter_key(), &0u64);
        Self::after_count_write(env);
    }

    /// Counter writes share the instance TTL policy of every other mutation.
    fn after_count_write(env: &Env) {
        storage::extend_instance_ttl(env);
    }
}

#[contractimpl]
impl WatcherRegistry {
    // ── Lifecycle / admin set ───────────────────────────────────────────────

    /// Initialize the registry with a single bootstrap admin. Can only be called once.
    ///
    /// A second call returns [`ContractError::AlreadyInitialized`] rather than
    /// silently succeeding. This is intentional: a hard error makes a
    /// re-initialization attempt visible instead of masking it. Deploy scripts
    /// that run against an existing contract ID should call
    /// [`WatcherRegistry::is_initialized`] first and skip `initialize` when it
    /// returns `true`.
    ///
    /// # Auth
    /// Requires a valid Stellar auth signature from `admin`.
    pub fn initialize(env: Env, admin: Address) -> Result<(), ContractError> {
        admin.require_auth();

        if storage::has_admins(&env) {
            return Err(ContractError::AlreadyInitialized);
        }

        storage::save_admins(&env, &vec![&env, admin.clone()]);

        env.events()
            .publish((symbol_short!("admin"), symbol_short!("init")), admin);

        Ok(())
    }

    /// Return `true` if [`WatcherRegistry::initialize`] has already been called.
    ///
    /// Read-only entrypoint, requires no authorization.
    #[must_use]
    pub fn is_initialized(env: Env) -> bool {
        storage::has_admins(&env)
    }

    /// Add a new admin to the admin set (any existing admin may call this).
    ///
    /// Idempotent — adding an address that is already an admin is a no-op.
    ///
    /// # Auth
    /// Requires a valid Stellar auth signature from `caller`, who must be an
    /// existing admin.
    pub fn add_admin(env: Env, caller: Address, new_admin: Address) -> Result<(), ContractError> {
        caller.require_auth();
        guards::assert_admin(&env, &caller)?;
        guards::assert_not_paused(&env)?;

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
    /// Refuses to remove the last admin to prevent the contract from becoming
    /// permanently unmanageable, and returns [`ContractError::NotAdmin`] when
    /// `target_admin` is not in the set, so a mistyped address cannot silently
    /// succeed.
    ///
    /// An admin may remove themselves (`caller == target_admin`) as long as at
    /// least one other admin remains; a successful self-removal additionally
    /// emits `("admin", "self_remove")` with data `caller` for auditability,
    /// since it is usually a mistake.
    ///
    /// # Auth
    /// Requires a valid Stellar auth signature from `caller`, who must be an
    /// existing admin.
    pub fn remove_admin(
        env: Env,
        caller: Address,
        target_admin: Address,
    ) -> Result<(), ContractError> {
        caller.require_auth();
        guards::assert_admin(&env, &caller)?;
        guards::assert_not_paused(&env)?;

        let admins = storage::load_admins(&env);
        if admins.len() <= 1 {
            return Err(ContractError::LastAdmin);
        }
        if !admins.contains(&target_admin) {
            return Err(ContractError::NotAdmin);
        }

        let mut updated: Vec<Address> = vec![&env];
        for admin in admins.iter() {
            if admin != target_admin {
                updated.push_back(admin);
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
    /// This replaces the **entire** admin set with a single new admin. Use
    /// [`add_admin`] + [`remove_admin`] to rotate one member of a multi-admin
    /// set without losing the others.
    ///
    /// Emits an `("admin", "transfer")` event recording both the old and new admin.
    ///
    /// # Errors
    /// [`ContractError::MultipleAdminsExist`] when the admin set has more than
    /// one member.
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

        storage::save_admins(&env, &vec![&env, new_admin.clone()]);

        env.events().publish(
            (symbol_short!("admin"), symbol_short!("transfer")),
            (admin, new_admin),
        );

        Ok(())
    }

    /// Get all current admin addresses.
    ///
    /// Returns `Err(NotInitialized)` if the contract has not been initialized.
    pub fn get_admins(env: Env) -> Result<Vec<Address>, ContractError> {
        if !storage::has_admins(&env) {
            return Err(ContractError::NotInitialized);
        }
        Ok(storage::load_admins(&env))
    }

    /// Get the primary admin address (first in the admin set).
    ///
    /// Kept for backwards compatibility; prefer [`get_admins`] when the full
    /// admin set is needed.
    ///
    /// # Errors
    /// [`ContractError::NotInitialized`] before `initialize` has been called.
    pub fn get_admin(env: Env) -> Result<Address, ContractError> {
        let admins = Self::get_admins(env)?;
        // save_admins guarantees at least one entry after initialization.
        Ok(admins.get(0).unwrap())
    }

    /// Check whether a given address is an admin of the registry.
    ///
    /// Returns `false` (not an error) if the contract has not been initialized.
    /// Read-only entrypoint, requires no authorization.
    #[must_use]
    pub fn is_admin(env: Env, address: Address) -> bool {
        storage::has_admins(&env) && storage::load_admins(&env).contains(&address)
    }

    // ── Watcher registration ────────────────────────────────────────────────

    /// Register an authorized watcher node (any admin may call this).
    ///
    /// Idempotent — registering an already-authorized watcher is a no-op.
    /// `expires_at` is an optional Unix-seconds timestamp from the ledger
    /// clock after which the watcher stops being authorized.
    ///
    /// # Errors
    /// [`ContractError::WatcherLimitExceeded`] when the registration would
    /// exceed [`MAX_WATCHERS`], and [`ContractError::LabelTooLong`] when a
    /// supplied label exceeds [`MAX_LABEL_BYTES`] bytes.
    ///
    /// # Events
    /// Emits `("watcher", "register")` with data `(watcher: Address)` and a
    /// `("watcher", "capacity")` event once the live count reaches
    /// [`CAPACITY_WARN_PERCENT`] percent of [`MAX_WATCHERS`].
    pub fn register_watcher(
        env: Env,
        admin: Address,
        watcher: Address,
        expires_at: Option<u64>,
        label: Option<String>,
    ) -> Result<(), ContractError> {
        Self::register_watcher_inner(&env, &admin, &watcher, expires_at, label)
    }

    /// Register a watcher with a human-readable `label`.
    ///
    /// Same semantics as [`WatcherRegistry::register_watcher`]; kept as a
    /// separate entrypoint so callers that always pass a label read clearly.
    pub fn register_watcher_with_label(
        env: Env,
        admin: Address,
        watcher: Address,
        expires_at: Option<u64>,
        label: Option<String>,
    ) -> Result<(), ContractError> {
        Self::register_watcher_inner(&env, &admin, &watcher, expires_at, label)
    }

    /// Shared body of both registration entrypoints.
    fn register_watcher_inner(
        env: &Env,
        admin: &Address,
        watcher: &Address,
        expires_at: Option<u64>,
        label: Option<String>,
    ) -> Result<(), ContractError> {
        admin.require_auth();
        guards::assert_admin(env, admin)?;
        guards::assert_not_paused(env)?;

        if let Some(label) = &label {
            if label.len() > MAX_LABEL_BYTES {
                return Err(ContractError::LabelTooLong);
            }
        }

        let mut watchers = storage::load_watchers(env);
        if watchers.contains(watcher) {
            return Ok(()); // already registered, idempotent
        }
        if Self::load_count(env) >= u64::from(MAX_WATCHERS) {
            return Err(ContractError::WatcherLimitExceeded);
        }
        watchers.push_back(watcher.clone());
        storage::save_watchers(env, &watchers);

        // One counter write through the shared store, not a hand-rolled one (#661).
        Self::increment_count(env)?;

        storage::save_info(
            env,
            &WatcherInfo {
                address: watcher.clone(),
                label: label.unwrap_or_else(|| String::from_str(env, "")),
                registered_at: env.ledger().timestamp(),
                registered_by: admin.clone(),
            },
        );
        if expires_at.is_some() {
            storage::set_expiry(env, watcher, expires_at);
        }

        Self::maybe_emit_capacity(env);

        env.events().publish(
            (symbol_short!("watcher"), symbol_short!("register")),
            watcher,
        );

        Ok(())
    }

    /// Register up to [`MAX_BATCH_SIZE`] watchers in one call.
    ///
    /// Already-registered and duplicate addresses are skipped. Returns the
    /// number of newly registered watchers and emits one `("watcher",
    /// "register")` event for each.
    ///
    /// # Errors
    /// [`ContractError::BatchTooLarge`] if `watchers.len() > MAX_BATCH_SIZE`;
    /// [`ContractError::WatcherLimitExceeded`] if the total would exceed
    /// [`MAX_WATCHERS`].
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
        for watcher in watchers.iter() {
            if !stored.contains(&watcher) {
                stored.push_back(watcher.clone());
                added.push_back(watcher);
            }
        }
        if stored.len() > MAX_WATCHERS {
            return Err(ContractError::WatcherLimitExceeded);
        }
        storage::save_watchers(&env, &stored);

        let now = env.ledger().timestamp();
        for watcher in added.iter() {
            Self::increment_count(&env)?;
            storage::save_info(
                &env,
                &WatcherInfo {
                    address: watcher.clone(),
                    label: String::from_str(&env, ""),
                    registered_at: now,
                    registered_by: admin.clone(),
                },
            );
            env.events().publish(
                (symbol_short!("watcher"), symbol_short!("register")),
                watcher,
            );
        }
        if !added.is_empty() {
            Self::maybe_emit_capacity(&env);
        }

        Ok(added.len())
    }

    /// Remove (deauthorize) a watcher (any admin may call this).
    ///
    /// Returns [`ContractError::WatcherNotFound`] if the watcher address is not
    /// currently registered; no state change or event occurs in that case.
    ///
    /// # Events
    /// Emits `("watcher", "remove")` with data `(watcher: Address)` when the
    /// watcher was present and has been removed. Dependent systems (e.g.
    /// `AlertRegistry` watcher-gating) should listen for this event to revoke
    /// trust immediately.
    pub fn remove_watcher(env: Env, admin: Address, watcher: Address) -> Result<(), ContractError> {
        admin.require_auth();
        guards::assert_admin(&env, &admin)?;
        guards::assert_not_paused(&env)?;

        let current = storage::load_watchers(&env);
        if !current.contains(&watcher) {
            return Err(ContractError::WatcherNotFound);
        }

        let mut updated: Vec<Address> = vec![&env];
        for candidate in current.iter() {
            if candidate != watcher {
                updated.push_back(candidate);
            }
        }
        storage::save_watchers(&env, &updated);
        storage::remove_info(&env, &watcher);
        storage::set_expiry(&env, &watcher, None);

        Self::decrement_count(&env);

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
    /// [`ContractError::BatchTooLarge`] and nothing is changed.
    ///
    /// # Events
    /// Emits `("watcher", "remove")` with data `(watcher: Address)` for each
    /// address that was actually removed.
    pub fn batch_remove_watchers(
        env: Env,
        admin: Address,
        watchers: Vec<Address>,
    ) -> Result<u32, ContractError> {
        admin.require_auth();
        guards::assert_admin(&env, &admin)?;

        if watchers.len() > MAX_BATCH_SIZE {
            return Err(ContractError::BatchTooLarge);
        }

        let mut current = storage::load_watchers(&env);
        let mut removed: Vec<Address> = vec![&env];
        for target in watchers.iter() {
            if current.contains(&target) && !removed.contains(&target) {
                current.remove(index_of(&current, &target));
                removed.push_back(target);
            }
        }

        if removed.is_empty() {
            return Ok(0);
        }

        storage::save_watchers(&env, &current);
        for watcher in removed.iter() {
            storage::remove_info(&env, &watcher);
            storage::set_expiry(&env, &watcher, None);
            Self::decrement_count(&env);
            env.events().publish(
                (symbol_short!("watcher"), symbol_short!("remove")),
                watcher,
            );
        }

        Ok(removed.len())
    }

    /// Atomically replace `old_watcher` with `new_watcher` in a single transaction.
    ///
    /// Useful for key rotation — the old address is deauthorized and the new
    /// address is authorized with no gap between the two operations.
    ///
    /// Returns [`ContractError::WatcherNotFound`] if `old_watcher` is not
    /// currently registered. If `new_watcher` is already registered the call
    /// still succeeds and the live count is unchanged, since one entry is
    /// removed and one kept.
    ///
    /// # Events
    /// Emits `("watcher", "remove")` for `old_watcher` and `("watcher",
    /// "replace")` with data `(old_watcher, new_watcher)`.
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
        if !watchers.contains(&old_watcher) {
            return Err(ContractError::WatcherNotFound);
        }

        let mut updated: Vec<Address> = vec![&env];
        for candidate in watchers.iter() {
            if candidate != old_watcher {
                updated.push_back(candidate);
            }
        }
        if !updated.contains(&new_watcher) {
            updated.push_back(new_watcher.clone());
        }
        storage::save_watchers(&env, &updated);

        storage::remove_info(&env, &old_watcher);
        storage::set_expiry(&env, &old_watcher, None);
        storage::save_info(
            &env,
            &WatcherInfo {
                address: new_watcher.clone(),
                label: String::from_str(&env, ""),
                registered_at: env.ledger().timestamp(),
                registered_by: admin,
            },
        );

        env.events().publish(
            (symbol_short!("watcher"), symbol_short!("remove")),
            old_watcher.clone(),
        );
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
    /// every affected address, and the live counter is reset to zero through
    /// the shared counter store (#661).
    pub fn clear_all_watchers(env: Env, admin: Address) -> Result<(), ContractError> {
        admin.require_auth();
        guards::assert_admin(&env, &admin)?;
        guards::assert_not_paused(&env)?;

        for watcher in storage::load_watchers(&env).iter() {
            storage::remove_info(&env, &watcher);
            storage::set_expiry(&env, &watcher, None);
            env.events().publish(
                (symbol_short!("watcher"), symbol_short!("remove")),
                watcher,
            );
        }

        storage::save_watchers(&env, &vec![&env]);
        Self::reset_count(&env);

        Ok(())
    }

    // ── Expiry ──────────────────────────────────────────────────────────────

    /// Set or clear the expiry of an already-registered watcher.
    ///
    /// Passing `None` makes the authorization permanent again. The registration
    /// timestamp recorded in the watcher's [`WatcherInfo`] is left untouched,
    /// so `get_watcher_registered_at` keeps answering with the original value.
    ///
    /// # Errors
    /// [`ContractError::WatcherNotFound`] if `watcher` is not registered.
    pub fn renew_watcher(
        env: Env,
        admin: Address,
        watcher: Address,
        new_expiry: Option<u64>,
    ) -> Result<(), ContractError> {
        admin.require_auth();
        guards::assert_admin(&env, &admin)?;
        guards::assert_not_paused(&env)?;

        if !storage::load_watchers(&env).contains(&watcher) {
            return Err(ContractError::WatcherNotFound);
        }
        storage::set_expiry(&env, &watcher, new_expiry);

        env.events().publish(
            (symbol_short!("watcher"), symbol_short!("renew")),
            (watcher, new_expiry),
        );
        Ok(())
    }

    // ── Reads ───────────────────────────────────────────────────────────────

    /// Return `true` if the address is an authorized watcher right now.
    ///
    /// Renamed from `is_authorized` for clarity in cross-contract call
    /// contexts — the name makes explicit *what* the address is being
    /// authorized as.
    #[must_use]
    pub fn is_watcher_authorized(env: Env, watcher: Address) -> bool {
        Self::is_watcher_authorized_at(env, watcher, env.ledger().timestamp())
    }

    /// Check whether `watcher` was (or is) authorized at the timestamp `at`.
    ///
    /// Intended for time-locked checks such as dispute resolution, where the
    /// question is "was this watcher authorized at time T?" rather than "is it
    /// authorized now?". Returns `true` when the watcher is registered and
    /// either has no expiry or `at <= expiry`; `false` when the watcher is not
    /// registered. The expiry boundary itself is inclusive.
    ///
    /// Read-only query: no auth is required and it works while paused.
    #[must_use]
    pub fn is_watcher_authorized_at(env: Env, watcher: Address, at: u64) -> bool {
        storage::extend_instance_ttl(&env);
        if !storage::load_watchers(&env).contains(&watcher) {
            return false;
        }
        match storage::get_expiry(&env, &watcher) {
            Some(expiry) => at <= expiry,
            None => true,
        }
    }

    /// Alias for [`is_watcher_authorized`] kept for backwards compatibility.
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

    /// Get the full list of authorized watcher addresses.
    #[must_use]
    pub fn get_all_watchers(env: Env) -> Vec<Address> {
        storage::load_watchers(&env)
    }

    /// Get one page of the authorized watcher list.
    ///
    /// `limit` is clamped to [`MAX_PAGE_LIMIT`] so a single call cannot return
    /// an unbounded response. Read-only, no auth.
    #[must_use]
    pub fn get_all_watchers_paginated(env: Env, offset: u32, limit: u32) -> Vec<Address> {
        let watchers = storage::load_watchers(&env);
        let effective_limit = limit.min(MAX_PAGE_LIMIT);
        let len = watchers.len();
        let start = offset.min(len);
        let end = offset.saturating_add(effective_limit).min(len);
        let mut page: Vec<Address> = vec![&env];
        for watcher in watchers
            .iter()
            .skip(start as usize)
            .take(end.saturating_sub(start) as usize)
        {
            page.push_back(watcher);
        }
        page
    }

    /// Get the number of registered watchers as a cheap u32 read, avoiding
    /// the cost of fetching and deserializing the full watcher list.
    #[must_use]
    pub fn get_watcher_count(env: Env) -> u32 {
        Self::load_count(&env).min(u64::from(u32::MAX)) as u32
    }

    /// Get the stored [`WatcherInfo`] record for `watcher`, or `None` when it
    /// is not registered (#426). Read-only, no auth.
    #[must_use]
    pub fn get_watcher_info(env: Env, watcher: Address) -> Option<WatcherInfo> {
        storage::load_info(&env, &watcher)
    }

    /// Return the ledger timestamp at which `watcher` was registered, or `None`
    /// if it is not registered. Read-only, no auth (#426).
    #[must_use]
    pub fn get_watcher_registered_at(env: Env, watcher: Address) -> Option<u64> {
        storage::load_info(&env, &watcher).map(|info| info.registered_at)
    }

    // ── Pause / circuit breaker ─────────────────────────────────────────────

    /// Pause or unpause the registry (circuit breaker). Any admin may call this.
    ///
    /// While paused, all mutating entrypoints except this one return
    /// [`ContractError::ContractPaused`]; reads and `is_watcher_authorized`
    /// keep working.
    ///
    /// Idempotent: setting the flag to its current value is a no-op and emits
    /// no event, so `admin.pause` / `admin.unpause` always mark a real
    /// transition (#446).
    pub fn set_paused(env: Env, admin: Address, paused: bool) -> Result<(), ContractError> {
        admin.require_auth();
        guards::assert_admin(&env, &admin)?;

        if storage::is_paused(&env) == paused {
            return Ok(());
        }
        storage::set_paused(&env, paused);

        let topic = if paused {
            symbol_short!("pause")
        } else {
            symbol_short!("unpause")
        };
        env.events().publish((symbol_short!("admin"), topic), admin);
        Ok(())
    }

    /// Return `true` if the registry is currently paused.
    #[must_use]
    pub fn is_paused(env: Env) -> bool {
        storage::is_paused(&env)
    }

    // ── Internal helpers ─────────────────────────────────────────────────────

    /// Emit a `("watcher", "capacity")` event with `(count, MAX_WATCHERS)`
    /// once the live count has reached the warning threshold.
    fn maybe_emit_capacity(env: &Env) {
        let count = Self::load_count(env);
        let threshold = u64::from(MAX_WATCHERS) * u64::from(CAPACITY_WARN_PERCENT) / 100;
        if count >= threshold && threshold > 0 {
            env.events().publish(
                (symbol_short!("watcher"), symbol_short!("capacity")),
                (count, u64::from(MAX_WATCHERS)),
            );
        }
    }
}

/// Position of `target` inside `list`, or the length when absent.
///
/// Only called after a `contains` check, so the fallback length is never used
/// to remove an entry.
fn index_of(list: &Vec<Address>, target: &Address) -> u32 {
    for (index, candidate) in list.iter().enumerate() {
        if candidate == *target {
            return index as u32;
        }
    }
    list.len()
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod watcher_tests;

#[cfg(test)]
mod batch_remove_tests;

#[cfg(test)]
mod authorization_tests;

#[cfg(test)]
mod watcher_stress_tests;
