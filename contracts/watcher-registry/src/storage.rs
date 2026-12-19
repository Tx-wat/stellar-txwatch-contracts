//! Storage helpers for the watcher registry.
//!
//! All reads and writes to instance and persistent storage go through these
//! functions so key layout and TTL policy live in one place. Counter state is
//! managed through the shared [`CounterStore`] trait (#661), not by ad-hoc
//! reads and writes of the `WatcherCount` key.

use soroban_sdk::{Address, Env, Map, Vec};

use crate::types::{DataKey, WatcherInfo};
use crate::DEFAULT_TTL;

/// Extend the instance storage TTL so a dormant registry is not archived.
pub fn extend_instance_ttl(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(DEFAULT_TTL, DEFAULT_TTL);
}

// ── Admin set ─────────────────────────────────────────────────────────────────

/// Returns `true` once the registry has an admin set.
pub fn has_admins(env: &Env) -> bool {
    env.storage().instance().has(&DataKey::Admins)
}

/// Load the admin set, or an empty vec when uninitialized.
pub fn load_admins(env: &Env) -> Vec<Address> {
    env.storage()
        .instance()
        .get(&DataKey::Admins)
        .unwrap_or_else(|| Vec::new(env))
}

/// Persist the admin set and refresh the instance TTL.
pub fn save_admins(env: &Env, admins: &Vec<Address>) {
    env.storage().instance().set(&DataKey::Admins, admins);
    extend_instance_ttl(env);
}

// ── Watcher list ─────────────────────────────────────────────────────────────

/// Load the authorized watcher list, or an empty vec.
pub fn load_watchers(env: &Env) -> Vec<Address> {
    env.storage()
        .instance()
        .get(&DataKey::Watchers)
        .unwrap_or_else(|| Vec::new(env))
}

/// Persist the authorized watcher list and refresh the instance TTL.
pub fn save_watchers(env: &Env, watchers: &Vec<Address>) {
    env.storage()
        .instance()
        .set(&DataKey::Watchers, watchers);
    extend_instance_ttl(env);
}

// ── Expiries ──────────────────────────────────────────────────────────────────

/// Load the watcher expiry map (`watcher -> expires_at`).
pub fn load_expiries(env: &Env) -> Map<Address, u64> {
    env.storage()
        .instance()
        .get(&DataKey::Expiries)
        .unwrap_or_else(|| Map::new(env))
}

/// Set (`Some`) or clear (`None`) a watcher's expiry timestamp.
pub fn set_expiry(env: &Env, watcher: &Address, expires_at: Option<u64>) {
    let mut expiries = load_expiries(env);
    match expires_at {
        Some(expiry) => expiries.set(watcher.clone(), expiry),
        None => {
            expiries.remove(watcher.clone());
        }
    }
    env.storage().instance().set(&DataKey::Expiries, &expiries);
}

/// Read a watcher's expiry timestamp, if one is set.
pub fn get_expiry(env: &Env, watcher: &Address) -> Option<u64> {
    load_expiries(env).get(watcher.clone())
}

// ── Watcher metadata ──────────────────────────────────────────────────────────

/// Persist a [`WatcherInfo`] record and extend its TTL.
pub fn save_info(env: &Env, info: &WatcherInfo) {
    let key = DataKey::WatcherInfo(info.address.clone());
    env.storage().persistent().set(&key, info);
    env.storage()
        .persistent()
        .extend_ttl(&key, DEFAULT_TTL, DEFAULT_TTL);
}

/// Load the [`WatcherInfo`] record for `watcher`, if present.
pub fn load_info(env: &Env, watcher: &Address) -> Option<WatcherInfo> {
    env.storage()
        .persistent()
        .get(&DataKey::WatcherInfo(watcher.clone()))
}

/// Drop the [`WatcherInfo`] record for `watcher`.
pub fn remove_info(env: &Env, watcher: &Address) {
    env.storage()
        .persistent()
        .remove(&DataKey::WatcherInfo(watcher.clone()));
}

// ── Pause / circuit breaker ────────────────────────────────────────────────────

/// Returns `true` if the registry is currently paused.
pub fn is_paused(env: &Env) -> bool {
    env.storage()
        .instance()
        .get(&DataKey::Paused)
        .unwrap_or(false)
}

/// Persist the paused flag in instance storage.
pub fn set_paused(env: &Env, paused: bool) {
    env.storage().instance().set(&DataKey::Paused, &paused);
}
