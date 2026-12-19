//! Types shared by both `stellar-txwatch-contracts` registries (#661).
//!
//! Both contracts maintain a numeric counter in instance storage:
//!
//! * `alert-registry` keeps a **monotonic** `NextId` counter that allocates
//!   alert IDs and backs `get_alert_count`.
//! * `watcher-registry` keeps a live `WatcherCount` that is incremented on
//!   registration, decremented on removal and reset by `clear_all_watchers`.
//!
//! Until now each contract grew its own read/increment/decrement/reset helpers,
//! and they drifted (different overflow handling, different storage
//! instances). The [`CounterStore`] trait centralises that management so both
//! contracts share one implementation of the storage mechanics and only
//! declare their own key, error type and TTL policy.
//!
//! The trait lives here rather than in `contracts/test-utils` because
//! `test-utils` is a dev-only helper crate that depends on both contracts;
//! the contracts cannot depend back on it without a dependency cycle. This
//! crate has no dependency on either contract, so both can depend on it and
//! `test-utils` re-exports the trait for the test suites.

use soroban_sdk::{Env, IntoVal, Val};

/// Shared management of a numeric counter kept in instance storage (#661).
///
/// Implementors declare:
///
/// * [`CounterStore::Key`] — the contract storage key the counter lives under.
/// * [`CounterStore::Error`] — the contract error returned on overflow.
/// * [`CounterStore::counter_key`] — the key instance for this counter.
/// * [`CounterStore::increment_count`] — the only counter write every contract
///   must define itself, because each contract reports overflow through its
///   own error enum and applies its own TTL policy.
///
/// [`decrement_count`] and [`reset_count`] have default implementations that
/// are correct for **live** counters (they saturate at zero). Monotonic
/// counters, such as the alert-registry `NextId`, must override them with
/// no-ops so the "never decreases" guarantee documented on
/// `AlertRegistry::get_alert_count` keeps holding.
pub trait CounterStore {
    /// Storage key type holding the counter (a `#[contracttype]` enum).
    type Key: IntoVal<Env, Val>;
    /// Contract error type used to report counter overflow.
    type Error;

    /// Return the storage key this counter is stored under.
    fn counter_key() -> Self::Key;

    /// Read the current counter value, defaulting to `0` when unset.
    fn load_count(env: &Env) -> u64 {
        env.storage()
            .instance()
            .get(&Self::counter_key())
            .unwrap_or(0u64)
    }

    /// Read the counter and advance it by one, returning the **previous** value.
    fn increment_count(env: &Env) -> Result<u64, Self::Error>;

    /// Advance the counter by `amount`, returning the **previous** value.
    ///
    /// Defaults to repeated [`increment_count`] calls; implementors may provide
    /// a single-write version when they need one.
    fn increment_count_by(env: &Env, amount: u64) -> Result<u64, Self::Error> {
        let previous = Self::load_count(env);
        for _ in 0..amount {
            Self::increment_count(env)?;
        }
        Ok(previous)
    }

    /// Step the counter back by one, saturating at zero.
    ///
    /// No-op for monotonic counters unless overridden.
    fn decrement_count(env: &Env) {
        let count = Self::load_count(env).saturating_sub(1);
        env.storage().instance().set(&Self::counter_key(), &count);
        Self::after_count_write(env);
    }

    /// Set the counter back to zero.
    ///
    /// No-op for monotonic counters unless overridden.
    fn reset_count(env: &Env) {
        env.storage().instance().set(&Self::counter_key(), &0u64);
        Self::after_count_write(env);
    }

    /// Hook invoked after every counter write, so implementations can extend
    /// the instance TTL exactly the way their other entrypoints do (#212).
    fn after_count_write(env: &Env) {
        let _ = env;
    }
}
