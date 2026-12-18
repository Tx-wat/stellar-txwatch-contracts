//! Storage helpers for the watcher registry.
//!
//! All reads and writes to instance and persistent storage go through these
//! functions so that key layout and TTL policy live in one place. `lib.rs`
//! never touches `env.storage()` directly.

use soroban_sdk::{Address, Env, Vec};

use crate::types::{DataKey, WatcherInfo};

/// Default TTL (in ledgers) used when extending instance and persistent
/// storage. ~30 days at 5s/ledger.
///
/// Deliberately longer than the `alert-registry` default (`120_960`, ~7 days):
/// the watcher set changes infrequently, while alert data is written often.
/// See `docs/ttl.md`.
pub const DEFAULT_TTL: u32 = 518_400;

// ── Instance TTL ─────────────────────────────────────────────────────────────

/// Extend the instance storage TTL so a dormant registry is not archived.
pub fn extend_instance_ttl(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(DEFAULT_TTL, DEFAULT_TTL);
}

// ── Admin set ────────────────────────────────────────────────────────────────

/// Load the admin set, or an empty vec when uninitialized.
pub fn load_admins(env: &Env) -> Vec<Address> {
    env.storage()
        .instance()
        .get(&DataKey::Admins)
        .unwrap_or_else(|| Vec::new(env))
}

/// Persist the admin set.
pub fn save_admins(env: &Env, admins: &Vec<Address>) {
    env.storage().instance().set(&DataKey::Admins, admins);
    extend_instance_ttl(env);
}

/// Return `true` when `caller` is in the admin set.
pub fn is_admin(env: &Env, caller: &Address) -> bool {
    let admins = load_admins(env);
    for i in 0..admins.len() {
        if admins.get(i).unwrap() == *caller {
            return true;
        }
    }
    false
}

// ── Watcher set (enumeration index) ───────────────────────────────────────────

/// Load the authorized watcher list, or an empty vec.
pub fn load_watchers(env: &Env) -> Vec<Address> {
    env.storage()
        .instance()
        .get(&DataKey::Watchers)
        .unwrap_or_else(|| Vec::new(env))
}

/// Persist the authorized watcher list.
pub fn save_watchers(env: &Env, watchers: &Vec<Address>) {
    env.storage().instance().set(&DataKey::Watchers, watchers);
    extend_instance_ttl(env);
}

/// Return `true` when `watcher` is in the enumeration index.
pub fn is_registered(env: &Env, watcher: &Address) -> bool {
    load_watchers(env).contains(watcher)
}

// ── Watcher count ────────────────────────────────────────────────────────────

/// Load the watcher count.
pub fn load_watcher_count(env: &Env) -> u32 {
    env.storage()
        .instance()
        .get(&DataKey::WatcherCount)
        .unwrap_or(0u32)
}

/// Overwrite the watcher count (used by `clear_all_watchers`).
pub fn set_watcher_count(env: &Env, count: u32) {
    env.storage()
        .instance()
        .set(&DataKey::WatcherCount, &count);
}

/// Increment the watcher count by one.
pub fn increment_watcher_count(env: &Env) {
    set_watcher_count(env, load_watcher_count(env).saturating_add(1));
}

/// Decrement the watcher count by one, saturating at zero.
pub fn decrement_watcher_count(env: &Env) {
    set_watcher_count(env, load_watcher_count(env).saturating_sub(1));
}

// ── Circuit breaker ──────────────────────────────────────────────────────────

/// Return `true` while the registry is paused.
pub fn is_paused(env: &Env) -> bool {
    env.storage()
        .instance()
        .get(&DataKey::Paused)
        .unwrap_or(false)
}

/// Set or clear the paused flag.
pub fn set_paused(env: &Env, paused: bool) {
    env.storage().instance().set(&DataKey::Paused, &paused);
    extend_instance_ttl(env);
}

// ── Per-watcher records ──────────────────────────────────────────────────────

/// Load the [`WatcherInfo`] record for `watcher`, or `None` when unregistered.
pub fn load_info(env: &Env, watcher: &Address) -> Option<WatcherInfo> {
    let key = DataKey::WatcherInfo(watcher.clone());
    env.storage().persistent().get(&key)
}

/// Persist a [`WatcherInfo`] record and extend its TTL.
pub fn save_info(env: &Env, info: &WatcherInfo) {
    let key = DataKey::WatcherInfo(info.address.clone());
    env.storage().persistent().set(&key, info);
    env.storage()
        .persistent()
        .extend_ttl(&key, DEFAULT_TTL, DEFAULT_TTL);
    extend_instance_ttl(env);
}

/// Delete the [`WatcherInfo`] record for `watcher`.
pub fn remove_info(env: &Env, watcher: &Address) {
    env.storage()
        .persistent()
        .remove(&DataKey::WatcherInfo(watcher.clone()));
}

/// Extend the TTL of an existing [`WatcherInfo`] record on read.
pub fn extend_info_ttl(env: &Env, watcher: &Address) {
    let key = DataKey::WatcherInfo(watcher.clone());
    if env.storage().persistent().has(&key) {
        env.storage()
            .persistent()
            .extend_ttl(&key, DEFAULT_TTL, DEFAULT_TTL);
    }
}

/// Set (`Some`) or clear (`None`) a watcher's expiry timestamp (#622).
///
/// `expires_at` is a timestamp in Unix seconds (`env.ledger().timestamp()`
/// units). The expiry is a field of the watcher record, so clearing it makes
/// the authorization permanent again.
pub fn set_expiry(env: &Env, watcher: &Address, expires_at: Option<u64>) {
    let mut info = match load_info(env, watcher) {
        Some(info) => info,
        None => return,
    };
    info.expires_at = expires_at;
    save_info(env, &info);
}

/// Return `true` when the watcher is registered and authorized at time `at`.
///
/// Authorization is inclusive of the expiry boundary: a watcher whose expiry is
/// `T` is still authorized at `T`, and is rejected from `T + 1` onwards.
pub fn is_watcher_authorized_at(env: &Env, watcher: &Address, at: u64) -> bool {
    extend_instance_ttl(env);
    match load_info(env, watcher) {
        Some(info) => match info.expires_at {
            Some(exp) => at <= exp,
            None => true,
        },
        None => false,
    }
}
