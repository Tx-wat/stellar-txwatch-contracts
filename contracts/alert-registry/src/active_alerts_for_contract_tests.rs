//! Tests for `get_active_alerts_for_contract` filtering out inactive alerts
//! (#394 / #612).

#![cfg(test)]

use soroban_sdk::{testutils::Address as _, vec, Address, Env, String};

use crate::{AlertRegistry, AlertRegistryClient};

fn setup() -> (Env, AlertRegistryClient<'static>) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(AlertRegistry, ());
    (env.clone(), AlertRegistryClient::new(&env, &contract_id))
}

fn register(
    env: &Env,
    client: &AlertRegistryClient<'static>,
    owner: &Address,
    target: &Address,
    label: &str,
) -> u64 {
    client.register_alert(
        owner,
        target,
        &String::from_str(env, label),
        &String::from_str(
            env,
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        ),
        &vec![env, String::from_str(env, "rule:transfer")],
        &None,
    )
}

/// Two alerts are registered for the same contract `C`; after one of them is
/// deactivated, the query for `C` returns only the alert that is still active.
#[test]
fn inactive_alert_is_excluded_from_the_active_list_for_its_contract() {
    let (env, client) = setup();
    let owner = Address::generate(&env);
    let contract = Address::generate(&env);

    let _keep_id = register(&env, &client, &owner, &contract, "keep");
    let drop_id = register(&env, &client, &owner, &contract, "drop");

    client.set_alert_active(&owner, &drop_id, &false);

    // The unfiltered contract index still holds both alerts.
    assert_eq!(client.get_alerts_for_contract(&owner, &contract).len(), 2);

    let results = client
        .get_active_alerts_for_contract(&owner, &contract)
        .unwrap();
    assert_eq!(results.len(), 1);
    let returned = results.get(0).unwrap();
    assert_eq!(returned.label, String::from_str(&env, "keep"));
    assert!(returned.active);
}
