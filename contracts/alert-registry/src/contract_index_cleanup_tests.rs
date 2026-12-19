//! Tests verifying that `remove_alert` cleans up both `OwnerIndex` and
//! `ContractIndex` entries (#606).
//!
//! After the only alert for a contract is removed,
//! `get_alerts_for_contract` must return an empty vec for that contract.

#![cfg(test)]

use soroban_sdk::{
    testutils::Address as _,
    vec, Address, Env, String,
};

use crate::{AlertRegistry, AlertRegistryClient};

const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn setup() -> (Env, AlertRegistryClient<'static>) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(AlertRegistry, ());
    let client = AlertRegistryClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);
    (env, client)
}

/// Register one alert for contract C, remove it, then assert that
/// `get_alerts_for_contract(querier, C)` returns an empty vec.
#[test]
fn remove_alert_clears_contract_index() {
    let (env, client) = setup();
    let owner = Address::generate(&env);
    let contract_c = Address::generate(&env);
    let querier = Address::generate(&env);

    let id = client.register_alert(
        &owner,
        &contract_c,
        &String::from_str(&env, "my alert"),
        &String::from_str(&env, HASH),
        &vec![&env, String::from_str(&env, "rule:transfer")],
        &None,
    );

    // Sanity check: the alert is visible before removal.
    assert_eq!(
        client.get_alerts_for_contract(&querier, &contract_c).len(),
        1,
        "alert must appear in ContractIndex before removal"
    );

    client.remove_alert(&owner, &id);

    // After removal the ContractIndex must be empty.
    assert_eq!(
        client.get_alerts_for_contract(&querier, &contract_c).len(),
        0,
        "get_alerts_for_contract must return empty after the only alert is removed"
    );
}

/// Removing one of two alerts for a contract must leave the other in the index.
#[test]
fn remove_one_of_two_alerts_leaves_the_other() {
    let (env, client) = setup();
    let owner = Address::generate(&env);
    let contract_c = Address::generate(&env);
    let querier = Address::generate(&env);

    let id1 = client.register_alert(
        &owner,
        &contract_c,
        &String::from_str(&env, "alert 1"),
        &String::from_str(&env, HASH),
        &vec![&env, String::from_str(&env, "rule:transfer")],
        &None,
    );
    let _id2 = client.register_alert(
        &owner,
        &contract_c,
        &String::from_str(&env, "alert 2"),
        &String::from_str(&env, HASH),
        &vec![&env, String::from_str(&env, "rule:transfer")],
        &None,
    );

    client.remove_alert(&owner, &id1);

    assert_eq!(
        client.get_alerts_for_contract(&querier, &contract_c).len(),
        1,
        "one alert must remain in ContractIndex after the other is removed"
    );
}
