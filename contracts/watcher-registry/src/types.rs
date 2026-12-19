//! Types for the watcher registry contract.
//!
//! `ContractError`, `DataKey` and `WatcherInfo` are declared once here and
//! re-exported from the crate root so the contract code, its bindings and the
//! test suites all reference a single definition.

use soroban_sdk::{contracterror, contracttype, Address, String};

// ── Errors ────────────────────────────────────────────────────────────────────

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum ContractError {
    AlreadyInitialized = 1,
    Unauthorized = 2,
    NotInitialized = 3,
    /// Returned when trying to remove the last admin, which would lock the contract.
    LastAdmin = 4,
    /// Returned when the specified watcher is not currently registered.
    WatcherNotFound = 5,
    /// Returned by mutating entrypoints while the registry is paused.
    ContractPaused = 6,
    /// Returned when a batch exceeds `MAX_BATCH_SIZE`.
    BatchTooLarge = 7,
    /// Returned when registration would exceed `MAX_WATCHERS`.
    WatcherLimitExceeded = 8,
    /// Returned by `transfer_admin` when more than one admin is configured.
    MultipleAdminsExist = 9,
    /// Returned when a watcher label exceeds `MAX_LABEL_BYTES`.
    LabelTooLong = 10,
    /// Returned when `remove_admin` names an address that is not an admin.
    NotAdmin = 11,
    /// Returned when the watcher count counter would overflow.
    CounterOverflow = 12,
}

// ── Records ───────────────────────────────────────────────────────────────────

/// Metadata stored for every registered watcher.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WatcherInfo {
    /// The watcher's address.
    pub address: Address,
    /// Human-readable label supplied at registration (empty when none).
    pub label: String,
    /// Ledger timestamp at which the watcher was registered.
    pub registered_at: u64,
    /// Admin that performed the registration.
    pub registered_by: Address,
}

// ── Storage keys ─────────────────────────────────────────────────────────────

/// Storage key variants used to address instance and persistent entries.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DataKey {
    /// Stores the `Vec<Address>` of current admins.
    Admins,
    /// Stores the `Vec<Address>` of authorized watcher nodes.
    Watchers,
    /// Stores the running count of authorized watchers (#661).
    WatcherCount,
    /// Stores the paused flag (circuit breaker).
    Paused,
    /// Stores a `Map<Address, u64>` of watcher expiry timestamps.
    Expiries,
    /// Stores the [`WatcherInfo`] record for a single watcher (persistent).
    WatcherInfo(Address),
}
