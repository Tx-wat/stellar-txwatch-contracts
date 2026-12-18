//! Shared guard helpers for the watcher registry contract.
//!
//! Centralises the authorization and circuit-breaker checks used by
//! [`crate::WatcherRegistry`] so they are defined once and mirror the
//! `guards` module in `alert-registry`.

use soroban_sdk::{Address, Env};

use crate::{storage, ContractError};

/// Return `Ok(())` if `caller` is in the admin set.
///
/// Returns [`ContractError::NotInitialized`] when no admin set exists yet and
/// [`ContractError::Unauthorized`] when `caller` is not an admin.
pub fn assert_admin(env: &Env, caller: &Address) -> Result<(), ContractError> {
    if !env.storage().instance().has(&crate::DataKey::Admins) {
        return Err(ContractError::NotInitialized);
    }
    if storage::is_admin(env, caller) {
        Ok(())
    } else {
        Err(ContractError::Unauthorized)
    }
}

/// Return [`ContractError::ContractPaused`] when the circuit breaker is engaged.
///
/// Invoked at the top of every mutating entry point so that all writes halt
/// while read-only functions remain available.
pub fn assert_not_paused(env: &Env) -> Result<(), ContractError> {
    if storage::is_paused(env) {
        return Err(ContractError::ContractPaused);
    }
    Ok(())
}
