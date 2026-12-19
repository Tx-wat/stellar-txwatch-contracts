//! Tests for the alert ID counter overflow guard (#610).
//!
//! `next_id` uses `checked_add(1)` and returns
//! [`crate::ContractError::CounterOverflow`] instead of wrapping when the
//! counter reaches `u64::MAX`. These tests drive the stored `DataKey::NextId`
//! value directly so the boundary is reached without registering
//! `u64::MAX` alerts.

#![cfg(test)]

use soroban_sdk::{testutils::Address as _, vec, Address, Env, String};

use crate::{AlertRegistry, AlertRegistryClient, ContractError, DataKey};

fn setup() -> (Env, AlertRegistryClient<'static>) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(AlertRegistry, ());
    (env.clone(), AlertRegistryClient::new(&env, &contract_id))
}

/// Registers one well-formed alert for `owner` and returns its ID.
fn try_register(
    env: &Env,
    client: &AlertRegistryClient<'static>,
    owner: &Address,
) -> Result<u64, ContractError> {
    let target = Address::generate(env);
    client.try_register_alert(
        owner,
        &target,
        &String::from_str(env, "label"),
        &String::from_str(
            env,
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        ),
        &vec![env, String::from_str(env, "rule:transfer")],
        &None,
    )
}

/// With `NextId` pinned at `u64::MAX`, registration fails with
/// `CounterOverflow` instead of wrapping the counter.
#[test]
fn register_alert_fails_with_counter_overflow_at_u64_max() {
    let (env, client) = setup();
    let owner = Address::generate(&env);

    env.storage().instance().set(&DataKey::NextId, &u64::MAX);

    assert_eq!(
        try_register(&env, &client, &owner),
        Err(Ok(ContractError::CounterOverflow))
    );
}

/// One slot before the boundary the counter still works, and the registration
/// that consumes the last usable ID moves the counter to `u64::MAX`, so the
/// next registration fails with `CounterOverflow`.
#[test]
fn last_usable_id_is_assigned_then_counter_overflows() {
    let (env, client) = setup();
    let owner = Address::generate(&env);

    env.storage()
        .instance()
        .set(&DataKey::NextId, &(u64::MAX - 1));

    // The final ID is handed out normally.
    assert_eq!(try_register(&env, &client, &owner), Ok(u64::MAX - 1));

    // The counter now sits at `u64::MAX` and further registrations are refused.
    assert_eq!(
        try_register(&env, &client, &owner),
        Err(Ok(ContractError::CounterOverflow))
    );
}
