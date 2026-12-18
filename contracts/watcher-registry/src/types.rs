//! Shared types for the watcher registry: errors, storage keys, and the
//! per-watcher record.
//!
//! This module is the single source of truth for `ContractError`, `DataKey`
//! and `WatcherInfo`. `lib.rs` re-exports them at the crate root so callers
//! and test modules can `use watcher_registry::{ContractError, WatcherInfo}`.

use soroban_sdk::{contracterror, contracttype, Address, String};

// ── Errors ────────────────────────────────────────────────────────────────────

/// Error codes returned by [`crate::WatcherRegistry`] entrypoints.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum ContractError {
    /// `initialize` was called on an already-initialized registry.
    AlreadyInitialized = 1,
    /// The caller is not in the admin set.
    Unauthorized = 2,
    /// An admin-scoped entrypoint was called before `initialize`.
    NotInitialized = 3,
    /// Removing this admin would leave the registry with no admin at all.
    LastAdmin = 4,
    /// The watcher address is not currently registered.
    WatcherNotFound = 5,
    /// A mutating entrypoint was called while the registry is paused.
    ContractPaused = 6,
    /// A batch exceeds `MAX_BATCH_SIZE`.
    BatchTooLarge = 7,
    /// Registration would exceed `MAX_WATCHERS`.
    WatcherLimitExceeded = 8,
    /// `transfer_admin` was called while more than one admin is configured.
    MultipleAdminsExist = 9,
    /// A watcher label exceeds `MAX_LABEL_BYTES`.
    LabelTooLong = 10,
    /// `remove_admin` was called with an address that is not an admin (#454).
    NotAdmin = 11,
}

// ── Records ───────────────────────────────────────────────────────────────────

/// Metadata stored for every registered watcher.
///
/// One record is kept per watcher in **persistent** storage, keyed by address
/// (`DataKey::WatcherInfo`). The `Watchers` vec in instance storage stays the
/// enumeration index; the record is what makes `is_watcher_authorized` an O(1)
/// lookup and what carries the optional expiry.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WatcherInfo {
    /// The watcher's address.
    pub address: Address,
    /// Human-readable label; empty when none was supplied.
    pub label: String,
    /// Ledger timestamp (`env.ledger().timestamp()` units) at registration.
    pub registered_at: u64,
    /// Admin that performed the registration.
    pub registered_by: Address,
    /// Optional expiry in Unix seconds. `None` means the authorization never
    /// expires. `renew_watcher(..., None)` clears it back to `None`.
    pub expires_at: Option<u64>,
}

// ── Storage keys ─────────────────────────────────────────────────────────────

/// Storage key variants used to address instance and persistent entries.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DataKey {
    /// The `Vec<Address>` of current admins (instance).
    Admins,
    /// The `Vec<Address>` of authorized watcher addresses (instance). Used as
    /// the enumeration index; per-watcher data lives in `WatcherInfo`.
    Watchers,
    /// The running count of registered watchers as a `u32` (instance).
    WatcherCount,
    /// The paused flag (circuit breaker, instance).
    Paused,
    /// The [`WatcherInfo`] record for a single watcher (persistent).
    WatcherInfo(Address),
}
